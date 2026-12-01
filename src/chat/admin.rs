use super::*;

pub async fn get(State(path):State<PathBuf>,Path(action):Path<String>,h:HeaderMap,Query(q):Query<HashMap<String,String>>)->Response{
 task(move||{
  if action=="room"{
   if std::env::var("ORBITA_ALLOW_TEST_WRITES").as_deref()!=Ok("YES"){return Err(DENY)}
   let mut db=writable(&path)?;let t=now();let tx=sql(db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
   let u=user(&tx,&h,t)?;visibility::administrator(&tx,uid(&u)?)?;
   rate(&tx,&format!("reader:{}",uid(&u)?),100,60000,t)?;
   let data=dispatch(&tx,&u,"admin/reader",&json!({"room":query(&q,"id")?,"before":q.get("before").and_then(|v|v.parse::<i64>().ok())}),t)?;
   sql(tx.commit())?;return Ok(data)
  }
  let mut db=sql(open_readonly(&path))?;let tx=sql(db.transaction())?;let u=user(&tx,&h,now())?;let id=uid(&u)?;
  visibility::administrator(&tx,id)?;
  match action.as_str(){
   "visibility"=>{let v=visibility::settings(&tx,id)?;Ok(json!({"invisible":v["enabled"],"allowed":v["allowed"]}))},
   "audit"=>dispatch(&tx,&u,"admin/journal",&json!({"before":q.get("before").and_then(|s|s.parse::<i64>().ok())}),now()),
   "android-origin"=>{if !visibility::owner(&tx,id)?{return Err(DENY)}Ok(json!({"origin":sql(crate::android_origin(&tx))?}))},
   "overview"=>{
    let counts=one(&tx,"SELECT (SELECT count(*) FROM users) users,(SELECT count(*) FROM rooms) rooms,(SELECT count(*) FROM spaces) spaces,(SELECT count(*) FROM messages) messages,(SELECT coalesce(sum(size),0) FROM files) bytes",[])?.ok_or(DB)?;
    let calls=visibility::monitor(&tx,id,now())?;
    Ok(json!({"googleOAuth":crate::google::status(),"resources":crate::runtime::resource_snapshot(),"counts":counts,"calls":calls["calls"],"network":{"turnConfigured":crate::transport::ice(id,now()).1,"missing":["ORBITA_TURN_URLS","ORBITA_TURN_SECRET"]}}))
   },
   "list"=>{
    let term=q.get("q").map(String::as_str).unwrap_or("");if term.len()>256{return Err(BAD)}
    let offset=q.get("offset").and_then(|s|s.parse::<i64>().ok()).unwrap_or(0).clamp(0,1_000_000);
    let stmt=match query(&q,"kind")?{
     "users"=>"SELECT u.id,u.name,u.login,u.admin,u.banned,u.voiceBlocked,u.chatBlocked,EXISTS(SELECT 1 FROM service_config WHERE owner=u.id) owner FROM users u WHERE (instr(lower(u.name),lower(?1)) OR instr(u.login,lower(?1))) AND ?2 IS NOT NULL ORDER BY u.login LIMIT 100 OFFSET ?3",
     "spaces"=>"SELECT s.id,s.name,u.name ownerName,(SELECT count(*) FROM members WHERE space=s.id) memberCount FROM spaces s JOIN users u ON u.id=s.owner JOIN members m ON m.space=s.id AND m.user=?2 WHERE instr(lower(s.name),lower(?1)) ORDER BY s.name,s.id LIMIT 100 OFFSET ?3",
     "rooms"=>"SELECT r.id,r.name,r.kind,r.space,s.name spaceName,(SELECT count(*) FROM messages WHERE room=r.id) messageCount FROM rooms r LEFT JOIN spaces s ON s.id=r.space WHERE (EXISTS(SELECT 1 FROM members m WHERE m.space=r.space AND m.user=?2) OR EXISTS(SELECT 1 FROM room_members m WHERE m.room=r.id AND m.user=?2)) AND instr(lower(r.name||' '||coalesce(s.name,'')),lower(?1)) ORDER BY r.name,r.id LIMIT 100 OFFSET ?3",
     _=>return Err(BAD)};
    Ok(json!({"items":sql(rows(&tx,stmt,params![term,id,offset]))?}))
   },_=>Err(GONE)
  }
 }).await
}
pub async fn post(State(path):State<PathBuf>,Path(action):Path<String>,h:HeaderMap,Json(b):Json<Value>)->Response{
 task(move||perform(path,h,format!("admin/{action}"),b)).await
}
pub(super) fn change(db:&Connection,id:&str,route:&str,b:&Value,t:i64)->R<Value>{
 visibility::administrator(db,id)?;
 if route=="admin/kick"{
  let target=text(&b["user"],1,80)?;
  let call=one(db,"SELECT session,room FROM calls WHERE user=?",[target])?.ok_or(GONE)?;
  return visibility::kick(db,id,&json!({"user":target,"room":call["room"],"session":call["session"]}),t)
 }
 if route=="admin/message/delete"{
  let actor=json!({"id":id});let mid=text(&b["id"],1,80)?;
  let own=exists(db,"SELECT 1 FROM messages WHERE id=? AND user=?",params![mid,id])?;
  let result=dispatch(db,&actor,"messages/delete",b,t)?;
  if own{visibility::audit(db,id,"delete_message",mid,"панель",t)?;}return Ok(result)
 }
 if matches!(route,"admin/room/clear"|"admin/room/delete"|"admin/space/delete"){return manage_channel(db,id,route,b,t)}
 if matches!(route,"admin/member"|"admin/owner"){return membership(db,id,route,b,t)}
 let owner=visibility::owner(db,id)?;
 if route=="admin/android-origin"{
  if !owner{return Err(DENY)}
  let raw=text(&b["origin"],0,260)?;
  let origin=if raw.is_empty(){None}else{
   let url=url::Url::parse(raw).map_err(|_|BAD)?;
   if url.scheme()!="https"||url.host_str().is_none()||!url.username().is_empty()||url.password().is_some()||url.path()!="/"||url.query().is_some()||url.fragment().is_some(){return Err(BAD)}
   Some(url.origin().ascii_serialization())
  };
  exec(db,"UPDATE service_config SET android_origin=? WHERE slot=1",[&origin])?;
  visibility::audit(db,id,route,"android",raw,t)?;return Ok(json!({"origin":origin}))
 }
 if route=="admin/rename"{
  let target=text(&b["id"],1,80)?;let name=text(&b["name"],1,48)?;
  if b["kind"]=="space"{member(db,id,target,true)?;exec(db,"UPDATE spaces SET name=? WHERE id=?",params![name,target])?;}
  else{let r=room(db,id,target)?;member(db,id,r["space"].as_str().ok_or(DENY)?,true)?;exec(db,"UPDATE rooms SET name=? WHERE id=?",params![name,target])?;}
  visibility::audit(db,id,route,target,name,t)?;return Ok(json!({"ok":true}))
 }
 if !matches!(route,"admin/user"|"admin/password"|"admin/revoke"){return Err(GONE)}
 let target=text(&b["user"],1,80)?;
 let row=one(db,"SELECT admin FROM users WHERE id=?",[target])?.ok_or(GONE)?;
 if id!=target && (visibility::owner(db,target)?||row["admin"]==1&&!owner){return Err(DENY)}
 let mut revoke=true;
 let detail=match route{
  "admin/user"=>{
   if target==id{return Err(DENY)}
   let value=b["value"].as_bool().ok_or(BAD)?;
   let field=text(&b["field"],1,32)?;
   match field {
    "admin" if owner=>{if !value{
     let pass=b["password"].as_str().filter(|v|(5..=128).contains(&v.encode_utf16().count())).ok_or(BAD)?;
     exec(db,"UPDATE users SET password=?, recovery=NULL WHERE id=?",params![crate::auth::password(pass,&crate::auth::random()),target])?;
    }exec(db,"UPDATE users SET admin=? WHERE id=?",params![value,target])?;},
    "banned"=>{exec(db,"UPDATE users SET banned=? WHERE id=?",params![value,target])?;},
    "voiceBlocked"=>{exec(db,"UPDATE users SET voiceBlocked=? WHERE id=?",params![value,target])?;revoke=false;},
    "chatBlocked"=>{exec(db,"UPDATE users SET chatBlocked=? WHERE id=?",params![value,target])?;revoke=false;},
    _=>return Err(DENY)
   }
   if field=="voiceBlocked"&&value{exec(db,"DELETE FROM calls WHERE user=?",[target])?;}
   format!("{field}={value}")
  },
  "admin/password"=>{
   if target!=id&&!owner{return Err(DENY)}
   let pass=b["password"].as_str().filter(|s|(5..=128).contains(&s.encode_utf16().count())).ok_or(BAD)?;
   exec(db,"UPDATE users SET password=?,recovery=NULL WHERE id=?",params![crate::auth::password(pass,&crate::auth::random()),target])?;
   String::new()
  },_=>String::new()
 };
 if revoke{exec(db,"DELETE FROM sessions WHERE user=?",[target])?;exec(db,"DELETE FROM calls WHERE user=?",[target])?;}
 visibility::audit(db,id,route,target,&detail,t)?;
 Ok(json!({"ok":true,"reauthenticate":revoke&&id==target}))
}

pub(super) fn membership(db:&Connection,id:&str,route:&str,b:&Value,t:i64)->R<Value>{
 let space=text(&b["space"],1,80)?;
 let target=text(if route.starts_with("admin/"){&b["user"]}else{&b["target"]},1,80)?;
 let actor=member(db,id,space,true)?;let other=member(db,target,space,false)?;
 if target==id||other["role"]=="owner"{return Err(DENY)}
 let action=if route=="admin/owner"{
  if actor["role"]!="owner"{return Err(DENY)}
  exec(db,"UPDATE members SET role='admin' WHERE space=? AND user=?",params![space,id])?;
  exec(db,"UPDATE members SET role='owner' WHERE space=? AND user=?",params![space,target])?;
  exec(db,"UPDATE spaces SET owner=? WHERE id=?",params![target,space])?;"transfer_owner"
 }else if route=="members/remove"||b["remove"]==true{
  if other["role"]=="admin"&&actor["role"]!="owner"{return Err(DENY)}
  exec(db,"DELETE FROM calls WHERE user=? AND room IN(SELECT id FROM rooms WHERE space=?)",params![target,space])?;
  exec(db,"DELETE FROM members WHERE user=? AND space=?",params![target,space])?;"remove_member"
 }else{
  if actor["role"]!="owner"{return Err(DENY)}
  let role=b["role"].as_str().filter(|v|matches!(*v,"admin"|"member")).ok_or(BAD)?;
  exec(db,"UPDATE members SET role=? WHERE user=? AND space=?",params![role,target,space])?;"member_role"
 };
 visibility::audit(db,id,action,target,space,t)?;Ok(json!({"ok":true}))
}
fn clear(db:&Connection,room:&str,remove:bool)->R<()>{
 for q in ["DELETE FROM calls WHERE room=?","DELETE FROM signals WHERE room=?","DELETE FROM alerts WHERE room=?","DELETE FROM messages WHERE room=?","DELETE FROM files WHERE room=?","DELETE FROM room_activity WHERE room=?"]{exec(db,q,[room])?;}
 if remove{exec(db,"DELETE FROM room_members WHERE room=?",[room])?;exec(db,"DELETE FROM rooms WHERE id=?",[room])?;}Ok(())
}
pub async fn destructive(State(p):State<PathBuf>,Path((kind,action)):Path<(String,String)>,h:HeaderMap,Json(b):Json<Value>)->Response{
 task(move||perform(p,h,format!("admin/{kind}/{action}"),b)).await
}
fn manage_channel(db:&Connection,id:&str,route:&str,b:&Value,t:i64)->R<Value>{
 let key=text(&b["id"],1,80)?;
 if route=="admin/space/delete" {
  if member(db,id,key,true)?["role"]!="owner"{return Err(DENY)}
  for r in sql(rows(db,"SELECT id FROM rooms WHERE space=?",[key]))?{clear(db,r["id"].as_str().ok_or(DB)?,true)?;}
  for q in ["DELETE FROM invites WHERE space=?","DELETE FROM members WHERE space=?","DELETE FROM spaces WHERE id=?"]{exec(db,q,[key])?;}
 }else{
  let r=room(db,id,key)?;member(db,id,r["space"].as_str().ok_or(DENY)?,true)?;
  clear(db,key,route=="admin/room/delete")?;
 }
 visibility::audit(db,id,route,key,"",t)?;Ok(json!({"ok":true}))
}
