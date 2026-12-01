use super::*;
use axum::{extract::Request,body::{to_bytes,Body},http::header};
use std::{io::Write,path::Path as FsPath,sync::LazyLock};
const MIB:usize=1024*1024;
static TRANSFERS:LazyLock<tokio::sync::Semaphore>=LazyLock::new(||tokio::sync::Semaphore::new(3));
pub(crate) fn directory(db:&FsPath)->PathBuf{std::env::var_os("ORBITA_FILES").map(PathBuf::from).unwrap_or_else(||db.with_extension("files"))}
fn media(bytes:&[u8],claimed:&str)->Option<&'static str>{
 if bytes.starts_with(b"\x89PNG\r\n\x1a\n"){Some("image/png")}
 else if bytes.starts_with(&[255,216,255]){Some("image/jpeg")}
 else if bytes.starts_with(b"GIF87a")||bytes.starts_with(b"GIF89a"){Some("image/gif")}
 else if bytes.starts_with(b"RIFF")&&bytes.get(8..12)==Some(&b"WEBP"[..]){Some("image/webp")}
 else if bytes.starts_with(b"OggS"){Some("audio/ogg")}
 else if bytes.starts_with(&[0x1a,0x45,0xdf,0xa3]){Some(if claimed.starts_with("audio/webm"){"audio/webm"}else{"video/webm"})}
 else if bytes.get(4..8)==Some(&b"ftyp"[..]){Some(if claimed.starts_with("audio/mp4"){"audio/mp4"}else{"video/mp4"})}
 else if bytes.starts_with(b"RIFF")&&bytes.get(8..12)==Some(&b"WAVE"[..]){Some("audio/wav")}
 else {None}
}
fn permitted(db:&Connection,h:&HeaderMap,rid:Option<&str>)->R<String>{
 let u=user(db,h,now())?;let id=uid(&u)?;
 if let Some(r)=rid{if u["chatBlocked"]!=0{return Err(DENY)}let channel=room(db,id,r)?;dm_check(db,id,&channel)?;}
 Ok(id.into())
}
pub async fn upload(State(path):State<PathBuf>,Query(q):Query<HashMap<String,String>>,req:Request)->Response{
 let h=req.headers().clone();if let Err((s,e))=write_allowed(&h){return reply(s,json!({"error":e}))}
 let Ok(_slot)=TRANSFERS.try_acquire() else{return reply(S::TOO_MANY_REQUESTS,json!({"error":"Загрузка занята"}))};
 let rid=q.get("room").cloned();let limit=if rid.is_some(){25*MIB}else{5*MIB};
 let check={let p=path.clone();let h=h.clone();let r=rid.clone();tokio::task::spawn_blocking(move||permitted(&sql(open_readonly(&p))?,&h,r.as_deref())).await};
 match check {Ok(Ok(_))=>{},Ok(Err((s,e)))=>return reply(s,json!({"error":e})),Err(_)=>return reply(DB.0,json!({"error":DB.1}))}
 let data=match tokio::time::timeout(Duration::from_secs(90),to_bytes(req.into_body(),limit)).await{
  Ok(Ok(b)) if !b.is_empty()=>b,_=>return reply(S::PAYLOAD_TOO_LARGE,json!({"error":"Файл пуст, превышен лимит или истекло время загрузки"}))
 };
 task(move||{
  let name=h.get("x-filename").and_then(|v|v.to_str().ok()).unwrap_or("file");
  let decoded=percent_encoding::percent_decode_str(name).decode_utf8().map_err(|_|BAD)?;
  let name=decoded.trim();if name.is_empty()||name.chars().count()>240||name.chars().any(char::is_control){return Err(BAD)}
  let mime=media(&data,h.get("content-type").and_then(|s|s.to_str().ok()).unwrap_or("")).unwrap_or("application/octet-stream");if rid.is_none()&&!mime.starts_with("image/"){return Err(BAD)}
  let dir=directory(&path);std::fs::create_dir_all(&dir).map_err(|_|DB)?;
  let mut temp=tempfile::NamedTempFile::new_in(&dir).map_err(|_|DB)?;temp.write_all(&data).map_err(|_|DB)?;temp.as_file().sync_all().map_err(|_|DB)?;
  let mut db=writable(&path)?;let tx=sql(db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
  let who=permitted(&tx,&h,rid.as_deref())?;let t=now();rate(&tx,&format!("uploads:{who}"),30,3600000,t)?;
  let total:i64=sql(tx.query_row("SELECT coalesce(sum(size),0) FROM files",[],|r|r.get(0)))?;
  let quota=std::env::var("ORBITA_FILE_QUOTA_BYTES").ok().and_then(|s|s.parse::<i64>().ok()).unwrap_or(3*1024*1024*1024);
  if total.saturating_add(data.len() as i64)>quota{return Err((S::INSUFFICIENT_STORAGE,"Хранилище заполнено"))}
  let key=id();exec(&tx,"INSERT INTO files(id,user,room,name,type,size,created) VALUES(?,?,?,?,?,?,?)",params![key,who,rid,name,mime,data.len() as i64,t])?;
  if rid.is_none(){exec(&tx,"UPDATE users SET avatar=? WHERE id=?",params![key,who])?;}
  let out=dir.join(&key);temp.persist_noclobber(&out).map_err(|_|DB)?;
  if tx.commit().is_err(){let _=std::fs::remove_file(out);return Err(DB)}
  Ok(json!({"id":key,"name":name,"size":data.len(),"type":mime}))
 }).await
}
pub async fn download(State(path):State<PathBuf>,h:HeaderMap,Query(q):Query<HashMap<String,String>>)->Response{
 let result=tokio::task::spawn_blocking(move||->R<_>{
  let key=query(&q,"id")?;if Uuid::parse_str(key).is_err()||key.len()!=36{return Err(GONE)}
  let db=sql(open_readonly(&path))?;let u=user(&db,&h,now())?;let who=uid(&u)?;
  let f=one(&db,"SELECT room,user,type,name FROM files WHERE id=?",[key])?.ok_or(GONE)?;
  if let Some(rid)=f["room"].as_str(){room(&db,who,rid)?;}
  else if f["user"]!=who&&!exists(&db,"SELECT 1 FROM users WHERE avatar=?",[key])?{return Err(DENY)}
  let file=std::fs::File::open(directory(&path).join(key)).map_err(|_|GONE)?;
  let mime=match f["type"].as_str(){Some(t @ ("image/png"|"image/jpeg"|"image/webp"|"image/gif"|"video/mp4"|"video/webm"|"audio/webm"|"audio/mp4"|"audio/ogg"|"audio/wav"|"audio/mpeg"))=>t,_=>"application/octet-stream"}.to_owned();
  let attachment=format!("attachment; filename*=UTF-8''{}",percent_encoding::utf8_percent_encode(f["name"].as_str().unwrap_or("file"),percent_encoding::NON_ALPHANUMERIC));
  Ok((file,mime,attachment))
 }).await;
 match result{
  Ok(Ok((file,mime,attachment)))=>{
   let stream=tokio_util::io::ReaderStream::new(tokio::fs::File::from_std(file));
   let disposition=if mime!="application/octet-stream"{"inline".to_owned()}else{attachment};
   Response::builder().header(header::CONTENT_TYPE,mime).header(header::CONTENT_DISPOSITION,disposition).header(header::CACHE_CONTROL,"private, no-store").header(header::X_CONTENT_TYPE_OPTIONS,"nosniff").header("Content-Security-Policy","sandbox; default-src 'none'").body(Body::from_stream(stream)).unwrap()
  },Ok(Err((s,e)))=>reply(s,json!({"error":e})),Err(_)=>reply(DB.0,json!({"error":DB.1}))
 }
}
