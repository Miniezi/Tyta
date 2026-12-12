mod fcm;
pub mod push;
mod visibility;
pub mod events;
pub mod files;
pub mod admin;
pub mod extras;
// Local-only port of the original room, chat and WebRTC signalling API.
use crate::{reply, open_readonly, state_api::{rows,token,hash}};
use axum::{extract::{State,Path,Query},http::{HeaderMap,StatusCode as S},response::Response,Json};
use rusqlite::{Connection,OpenFlags,OptionalExtension,params};
use serde_json::{Value,json};
use std::{collections::HashMap,path::PathBuf,time::{Duration,SystemTime,UNIX_EPOCH}};
use uuid::Uuid;

type Error=(S,&'static str);
type R<T>=Result<T,Error>;
const BAD:Error=(S::BAD_REQUEST,"Некорректный запрос");
const DENY:Error=(S::FORBIDDEN,"Нет доступа");
const GONE:Error=(S::NOT_FOUND,"Не найдено");
const DB:Error=(S::INTERNAL_SERVER_ERROR,"Ошибка базы данных");
const OLD:Error=(S::CONFLICT,"Соединение устарело");
#[track_caller]
fn sql<T>(v:rusqlite::Result<T>)->R<T>{v.map_err(crate::storage::failure)}
fn now()->i64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64}
fn id()->String{Uuid::new_v4().to_string()}
fn text(v:&Value,min:usize,max:usize)->R<&str>{let s=v.as_str().ok_or(BAD)?.trim();if (min..=max).contains(&s.encode_utf16().count()){Ok(s)}else{Err(BAD)}}
fn query<'a>(q:&'a HashMap<String,String>,k:&str)->R<&'a str>{q.get(k).map(String::as_str).filter(|s|!s.is_empty()&&s.len()<=300).ok_or(BAD)}
fn opt(v:&Value)->R<Option<&str>>{if v.is_null()||v.as_str()==Some(""){Ok(None)}else{Ok(Some(text(v,1,80)?))}}
fn one(db:&Connection,s:&str,p:impl rusqlite::Params)->R<Option<Value>>{Ok(sql(rows(db,s,p))?.into_iter().next())}
fn exists(db:&Connection,s:&str,p:impl rusqlite::Params)->R<bool>{Ok(sql(db.query_row(s,p,|_|Ok(())).optional())?.is_some())}
fn exec(db:&Connection,s:&str,p:impl rusqlite::Params)->R<usize>{sql(db.execute(s,p))}
fn user(db:&Connection,h:&HeaderMap,t:i64)->R<Value>{let k=token(h);if k.is_empty(){return Err((S::UNAUTHORIZED,"Войдите в аккаунт"));}let u=one(db,"SELECT u.id,u.banned,u.chatBlocked,u.voiceBlocked FROM sessions s JOIN users u ON u.id=s.user WHERE s.hash=? AND s.expires>?",params![hash(&k),t])?.ok_or((S::UNAUTHORIZED,"Войдите в аккаунт"))?;if u["banned"]!=0{return Err(DENY)}Ok(u)}
fn uid(u:&Value)->R<&str>{u["id"].as_str().ok_or(DB)}
fn member(db:&Connection,u:&str,s:&str,admin:bool)->R<Value>{let m=one(db,"SELECT * FROM members WHERE space=? AND user=?",params![s,u])?.ok_or(DENY)?;if admin&&!matches!(m["role"].as_str(),Some("owner"|"admin")){return Err(DENY)}Ok(m)}
fn room(db:&Connection,u:&str,r:&str)->R<Value>{let v=one(db,"SELECT * FROM rooms WHERE id=?",[r])?.ok_or(GONE)?;if let Some(s)=v["space"].as_str(){member(db,u,s,false)?;}else if !exists(db,"SELECT 1 FROM room_members WHERE room=? AND user=?",params![r,u])?{return Err(DENY)}Ok(v)}
fn blocked(db:&Connection,a:&str,b:&str)->R<bool>{exists(db,"SELECT 1 FROM blocks WHERE (user=?1 AND target=?2) OR (user=?2 AND target=?1)",params![a,b])}
fn dm_check(db:&Connection,u:&str,r:&Value)->R<()> {if r["kind"]=="dm"{if let Some(o)=one(db,"SELECT user FROM room_members WHERE room=? AND user<>?",params![r["id"].as_str(),u])?{if blocked(db,u,o["user"].as_str().ok_or(DB)?)?{return Err(DENY)}}else{return Err((S::GONE,"Собеседник удалён или покинул переписку"))}}Ok(())}
fn write_allowed(h:&HeaderMap)->R<()> {if std::env::var("ORBITA_ALLOW_TEST_WRITES").as_deref()!=Ok("YES"){return Err((S::SERVICE_UNAVAILABLE,"Тестовая запись не включена"))}let origin=std::env::var("ORBITA_TEST_ORIGIN").map_err(|_|DENY)?;if h.get("origin").and_then(|v|v.to_str().ok())!=Some(origin.as_str()){return Err(DENY)}Ok(())}
fn writable(p:&PathBuf)->R<Connection>{let db=sql(Connection::open_with_flags(p,OpenFlags::SQLITE_OPEN_READ_WRITE))?;sql(db.busy_timeout(Duration::from_secs(5)))?;sql(db.execute_batch("PRAGMA foreign_keys=ON"))?;Ok(db)}
fn rate(db:&Connection,key:&str,limit:i64,window:i64,t:i64)->R<()> {let n:i64=sql(db.query_row("INSERT INTO attempts(key,count,until) VALUES(?1,1,?2) ON CONFLICT(key) DO UPDATE SET count=CASE WHEN until<=?3 THEN 1 ELSE count+1 END,until=CASE WHEN until<=?3 THEN excluded.until ELSE until END RETURNING count",params![key,t+window,t],|r|r.get(0)))?;if n>limit{return Err((S::TOO_MANY_REQUESTS,"Слишком много запросов"))}Ok(())}
async fn task(f:impl FnOnce()->R<Value>+Send+'static)->Response{match tokio::task::spawn_blocking(f).await{Ok(Ok(v))=>reply(S::OK,v),Ok(Err((s,e)))=>reply(s,json!({"error":e})),Err(_)=>reply(DB.0,json!({"error":DB.1}))}}
const MESSAGES:&str="SELECT m.*,u.name,u.avatar,f.name AS filename,f.type AS filetype,f.size AS filesize FROM messages m JOIN users u ON u.id=m.user LEFT JOIN files f ON f.id=m.file WHERE m.room=? AND m.created<? ORDER BY m.created DESC,m.id DESC LIMIT 80";
fn room_data(db:&Connection,u:&str,rid:&str,before:i64)->R<Value>{let r=room(db,u,rid)?;let mut msgs=sql(rows(db,MESSAGES,params![rid,before]))?;let more=msgs.len()==80;msgs.reverse();for m in &mut msgs{let mid=m["id"].as_str().ok_or(DB)?.to_owned();m["reactions"]=json!(sql(rows(db,"SELECT message,emoji,COUNT(*) AS count,GROUP_CONCAT(user) AS users FROM reactions WHERE message=? GROUP BY emoji",[&mid]))?);m["replyTo"]=match m["reply"].as_str(){Some(r)=>one(db,"SELECT m.id,m.body,u.name FROM messages m JOIN users u ON u.id=m.user WHERE m.id=? AND m.room=?",params![r,rid])?.unwrap_or_else(||json!({"id":r,"name":"Сообщение удалено","body":""})),None=>Value::Null};}let participants=if let Some(s)=r["space"].as_str(){sql(rows(db,"SELECT u.id,u.name,u.avatar,CASE WHEN json_extract((SELECT policy FROM presence_policy WHERE id=u.id),'$.lastSeen') OR (json_extract((SELECT policy FROM presence_policy WHERE id=u.id),'$.online') AND u.seen>CAST(strftime('%s','now') AS INTEGER)*1000-30000) THEN NULL ELSE u.seen END AS seen, CASE WHEN json_extract((SELECT policy FROM presence_policy WHERE id=u.id),'$.online') THEN 0 ELSE u.seen>CAST(strftime('%s','now') AS INTEGER)*1000-30000 END AS online,m.role FROM members m JOIN users u ON u.id=m.user WHERE m.space=? ORDER BY m.role,u.name LIMIT 200",[s]))?}else{sql(rows(db,"SELECT u.id,u.name,u.avatar,CASE WHEN json_extract((SELECT policy FROM presence_policy WHERE id=u.id),'$.lastSeen') OR (json_extract((SELECT policy FROM presence_policy WHERE id=u.id),'$.online') AND u.seen>CAST(strftime('%s','now') AS INTEGER)*1000-30000) THEN NULL ELSE u.seen END AS seen, CASE WHEN json_extract((SELECT policy FROM presence_policy WHERE id=u.id),'$.online') THEN 0 ELSE u.seen>CAST(strftime('%s','now') AS INTEGER)*1000-30000 END AS online FROM room_members m JOIN users u ON u.id=m.user WHERE m.room=?",[rid]))?};let activity=sql(rows(db,"SELECT u.id,u.name,CASE WHEN NOT coalesce(json_extract(p.policy,'$.entry'),0) THEN a.entered>?4 ELSE 0 END AS entered,CASE WHEN NOT coalesce(json_extract(p.policy,'$.typing'),0) THEN a.typing>?4 ELSE 0 END AS typing,CASE WHEN NOT coalesce(json_extract(p.policy,'$.reads'),0) THEN a.lastRead ELSE 0 END AS lastRead,CASE WHEN NOT coalesce(json_extract(p.policy,'$.active'),0) THEN a.published>?3 ELSE 0 END AS active FROM room_activity a JOIN users u ON u.id=a.user JOIN presence_policy p ON p.id=u.id WHERE a.room=?1 AND a.user<>?2 AND (EXISTS(SELECT 1 FROM room_members m WHERE m.room=a.room AND m.user=a.user) OR EXISTS(SELECT 1 FROM members m JOIN rooms r ON r.space=m.space WHERE r.id=a.room AND m.user=a.user)) AND (a.visited>?3 OR a.lastRead>0)",params![rid,u,now()-15000,now()-5000]))?.into_iter().filter(|a| ["entered","typing","lastRead","active"].iter().any(|k|a[*k].as_i64().unwrap_or(0)>0)).collect::<Vec<_>>();Ok(json!({"activity":activity,"room":r,"messages":msgs,"participants":participants,"hasMore":more}))}
pub async fn read_room(State(p):State<PathBuf>,h:HeaderMap,Query(q):Query<HashMap<String,String>>)->Response{task(move||{let mut db=sql(open_readonly(&p))?;let tx=sql(db.transaction())?;let u=user(&tx,&h,now())?;room_data(&tx,uid(&u)?,query(&q,"id")?,q.get("before").and_then(|s|s.parse().ok()).unwrap_or(now()+1))}).await}
pub async fn search_users(State(p):State<PathBuf>,h:HeaderMap,Query(q):Query<HashMap<String,String>>)->Response{task(move||{let db=sql(open_readonly(&p))?;let u=user(&db,&h,now())?;let s=query(&q,"q")?.trim().to_lowercase();if !(2..=24).contains(&s.len()){return Err(BAD)}let s=s.replace('\\',"\\\\").replace('%',"\\%").replace('_',"\\_")+"%";Ok(json!({"users":sql(rows(&db,"SELECT id,login,name,avatar FROM users WHERE id<>? AND login LIKE ? ESCAPE '\\' AND id NOT IN (SELECT user FROM blocks WHERE target=?) LIMIT 20",params![uid(&u)?,s,uid(&u)?]))?}))}).await}
fn call(db:&Connection,u:&str,s:&str,t:i64)->R<Value>{one(db,"SELECT * FROM calls WHERE user=? AND session=? AND expires>?",params![u,s,t])?.ok_or(OLD)}
fn dispatch(db:&Connection,u:&Value,route:&str,b:&Value,t:i64)->R<Value>{let uid=uid(u)?;match route{
"admin/reader"=>{
    visibility::administrator(db,uid)?;
    let rid=text(&b["room"],1,80)?;
    let v=room_data(db,uid,rid,b["before"].as_i64().unwrap_or(t+1))?;
    visibility::audit(db,uid,"read_room",rid,"Просмотр в панели",t)?;
    return Ok(v)
},
"admin/journal"=>{
    visibility::administrator(db,uid)?;
    let items=sql(rows(db,"SELECT * FROM audit WHERE (actor=?1 OR ?2) AND id<?3 ORDER BY id DESC LIMIT 100",params![uid,visibility::owner(db,uid)?,b["before"].as_i64().unwrap_or(i64::MAX)]))?;
    return Ok(json!({"items":items}))
},
"admin/settings"=>return visibility::settings(db,uid),
"admin/visibility"|"admin/grant"=>return visibility::change(db,uid,route,b,t),
"admin/monitor"=>return visibility::monitor(db,uid,t),
"admin/disconnect"=>return visibility::kick(db,uid,b,t),
"voice/metrics"=>return visibility::metrics(db,uid,b,t),
"room/activity"=>return visibility::activity(db,uid,b,t),
"members/remove"|"members/role"=>return admin::membership(db,uid,route,b,t),
"presence/pulse"=>{visibility::touch(db,uid,t)?;},
"profile"=>{
 let login=text(&b["login"],3,24)?.to_ascii_lowercase();
 if login=="graph"&&!exists(db,"SELECT 1 FROM users WHERE id=? AND login='graph'",[uid])?{return Err(DENY)}
 if !login.bytes().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||c==b'_'){return Err(BAD)}
 if exists(db,"SELECT 1 FROM users WHERE login=? AND id<>?",params![login,uid])?{return Err(OLD)}
 exec(db,"UPDATE users SET name=?,login=?,bio=? WHERE id=?",params![text(&b["name"],1,32)?,login,text(&b["bio"],0,300)?,uid])?;
},
"spaces/create"=>{let name=text(&b["name"],1,48)?;rate(db,&format!("rust-spaces:{uid}"),10,86400000,t)?;let s=id();exec(db,"INSERT INTO spaces(id,name,owner,created) VALUES(?,?,?,?)",params![s,name,uid,t])?;exec(db,"INSERT INTO members(space,user,role) VALUES(?,?,'owner')",params![s,uid])?;for (name,kind,ts) in [("общий","text",t),("Гостиная","voice",t+1)]{exec(db,"INSERT INTO rooms(id,space,name,kind,owner,created) VALUES(?,?,?,?,?,?)",params![id(),s,name,kind,uid,ts])?;}return Ok(json!({"id":s}));},
"spaces/invite"=>{let s=text(&b["space"],1,80)?;member(db,uid,s,true)?;let code=id().replace('-',"");exec(db,"INSERT INTO invites(code,space,expires) VALUES(?,?,?)",params![code,s,t+7*86400000])?;return Ok(json!({"code":code,"url":format!("{}/?invite={}",std::env::var("ORBITA_TEST_ORIGIN").map_err(|_|DENY)?,code)}));},
"spaces/join"=>{let v=one(db,"SELECT space FROM invites WHERE code=? AND expires>?",params![text(&b["code"],1,100)?,t])?.ok_or(GONE)?;exec(db,"INSERT OR IGNORE INTO members(space,user,role) VALUES(?,?,'member')",params![v["space"].as_str(),uid])?;return Ok(json!({"id":v["space"]}));},
"rooms/create"=>{let s=text(&b["space"],1,80)?;member(db,uid,s,true)?;let r=id();exec(db,"INSERT INTO rooms(id,space,name,kind,owner,created) VALUES(?,?,?,?,?,?)",params![r,s,text(&b["name"],1,40)?,if b["kind"]=="voice"{"voice"}else{"text"},uid,t])?;return Ok(json!({"id":r}));},
"friends/request"=>{let target=text(&b["target"],1,80)?;if target==uid||!exists(db,"SELECT 1 FROM users WHERE id=?",[target])?{return Err(BAD)}if blocked(db,uid,target)?{return Err(DENY)}if exists(db,"SELECT 1 FROM friends WHERE (sender=?1 AND target=?2) OR (sender=?2 AND target=?1)",params![uid,target])?{return Err(OLD)}exec(db,"INSERT INTO friends(sender,target,status,created) VALUES(?,?,'pending',?)",params![uid,target,t])?;exec(db,"INSERT INTO alerts(user,actor,kind,created) VALUES(?,?,'friend',?)",params![target,uid,t])?;},
"friends/respond"=>{let target=text(&b["target"],1,80)?;if b["accept"]==true{if blocked(db,uid,target)?{return Err(DENY)}if exec(db,"UPDATE friends SET status='accepted' WHERE sender=? AND target=? AND status='pending'",params![target,uid])?==0{return Err(GONE)}}else{exec(db,"DELETE FROM friends WHERE (sender=?1 AND target=?2) OR (sender=?2 AND target=?1)",params![uid,target])?;}},
"block"=>{let target=text(&b["target"],1,80)?;if target==uid||!exists(db,"SELECT 1 FROM users WHERE id=?",[target])?{return Err(BAD)}if b["block"]==true{exec(db,"INSERT OR IGNORE INTO blocks(user,target) VALUES(?,?)",params![uid,target])?;exec(db,"DELETE FROM friends WHERE (sender=?1 AND target=?2) OR (sender=?2 AND target=?1)",params![uid,target])?;}else{exec(db,"DELETE FROM blocks WHERE user=? AND target=?",params![uid,target])?;}},
"dm/create"|"group/create"=>{let a=b["users"].as_array().ok_or(BAD)?;let mut targets=Vec::new();for v in a{let target=text(v,1,80)?;if !targets.contains(&target){targets.push(target)}}if targets.is_empty()||targets.len()>9||targets.contains(&uid){return Err(BAD)}for target in &targets{if blocked(db,uid,target)?||!exists(db,"SELECT 1 FROM friends WHERE status='accepted' AND ((sender=?1 AND target=?2) OR (sender=?2 AND target=?1))",params![uid,target])?{return Err(DENY)}}let key=if route=="dm/create"&&targets.len()==1{let mut pair=[uid,targets[0]];pair.sort();Some(pair.join(":"))}else{None};if let Some(k)=&key{if let Some(v)=one(db,"SELECT id FROM rooms WHERE directKey=?",[k])?{return Ok(v)}}let r=id();exec(db,"INSERT INTO rooms(id,name,kind,owner,created,directKey) VALUES(?,?,?,?,?,?)",params![r,if key.is_some(){"Личные сообщения"}else{text(&b["name"],1,48)?},if key.is_some(){"dm"}else{"group"},uid,t,key])?;targets.push(uid);for target in targets{exec(db,"INSERT INTO room_members(room,user) VALUES(?,?)",params![r,target])?;}return Ok(json!({"id":r}));},
"messages/send"=>{if u["chatBlocked"]!=0{return Err(DENY)}let rid=text(&b["room"],1,80)?;let r=room(db,uid,rid)?;dm_check(db,uid,&r)?;let body=if b["body"].is_null(){""}else{text(&b["body"],0,4000)?};let file=opt(&b["file"])?;let reply=opt(&b["reply"])?;if body.is_empty()&&file.is_none(){return Err(BAD)}if let Some(f)=file{if !exists(db,"SELECT 1 FROM files WHERE id=? AND user=? AND room=?",params![f,uid,rid])?{return Err(DENY)}}if let Some(m)=reply{if !exists(db,"SELECT 1 FROM messages WHERE id=? AND room=?",params![m,rid])?{return Err(BAD)}}let mid=opt(&b["id"])?.map(str::to_owned).unwrap_or_else(id);if let Some(m)=one(db,"SELECT user,room FROM messages WHERE id=?",[&mid])?{if m["user"]!=uid||m["room"]!=rid{return Err(OLD)}return Ok(json!({"id":mid}));}exec(db,"INSERT INTO messages(id,room,user,body,file,reply,created) VALUES(?,?,?,?,?,?,?)",params![mid,rid,uid,body,file,reply,t])?;exec(db,"INSERT INTO alerts(user,actor,kind,room,message,created) SELECT u.id,?1,'message',?2,?3,?4 FROM users u WHERE u.id<>?1 AND u.banned=0 AND (EXISTS(SELECT 1 FROM members m JOIN rooms r ON r.space=m.space WHERE r.id=?2 AND m.user=u.id) OR EXISTS(SELECT 1 FROM room_members m WHERE m.room=?2 AND m.user=u.id)) AND NOT EXISTS(SELECT 1 FROM blocks b WHERE (b.user=u.id AND b.target=?1) OR (b.user=?1 AND b.target=u.id))",params![uid,rid,mid,t])?;return Ok(json!({"id":mid}));},
"messages/delete"=>{let mid=text(&b["id"],1,80)?;let m=one(db,"SELECT * FROM messages WHERE id=?",[mid])?.ok_or(GONE)?;let r=room(db,uid,m["room"].as_str().ok_or(DB)?)?;if m["user"]!=uid{member(db,uid,r["space"].as_str().ok_or(DENY)?,true)?;}if m["user"]!=uid {visibility::audit(db,uid,"delete_message",mid,r["id"].as_str().ok_or(DB)?,t)?;}exec(db,"DELETE FROM messages WHERE id=?",[mid])?;if let Some(file)=m["file"].as_str(){
exec(db,"DELETE FROM files WHERE id=?1 AND room=?2 AND NOT EXISTS(SELECT 1 FROM messages WHERE file=?1)",params![file,r["id"].as_str()])?;
}},
"voice/ice"=>{
 if u["voiceBlocked"]!=0{return Err(DENY)}
 let c=call(db,uid,text(&b["session"],1,80)?,t)?;let r=room(db,uid,c["room"].as_str().ok_or(DB)?)?;dm_check(db,uid,&r)?;
 let (servers,relay)=crate::transport::ice(uid,t);return Ok(json!({"iceServers":servers,"relay":relay}))
},
"voice/decline"=>{
 let invite=b["invite"].as_i64().ok_or(BAD)?;
 if exec(db,"UPDATE alerts SET seen=1,kind='declined' WHERE id=? AND user=? AND kind='call' AND seen=0",params![invite,uid])?!=1{return Err(OLD)}
 return Ok(json!({"ok":true}))
},
"voice/join"=>{if u["voiceBlocked"]!=0{return Err(DENY)}let rid=text(&b["room"],1,80)?;let r=room(db,uid,rid)?;if r["kind"]=="text"{return Err(BAD)}dm_check(db,uid,&r)?;if let Some(invite)=b["invite"].as_i64().filter(|v|*v>0){
 if !exists(db,"SELECT 1 FROM alerts a JOIN calls c ON c.user=a.actor AND c.room=a.room WHERE a.id=?1 AND a.user=?2 AND a.room=?3 AND a.kind='call' AND a.seen=0 AND a.created>?4-30000 AND c.expires>?4",params![invite,uid,rid,t])?{return Err(OLD)}
}
let count:i64=sql(db.query_row("SELECT COUNT(*) FROM calls WHERE room=? AND expires>? AND user<>?",params![rid,t,uid],|r|r.get(0)))?;if count>=8{return Err(OLD)}let moderator=exists(db,"SELECT 1 FROM users WHERE id=? AND admin=1",[uid])?;if moderator {visibility::audit(db,uid,"voice_join",rid,"Подключение модератора",t)?;}let sid=id();exec(db,"INSERT INTO calls(user,room,session,muted,expires) VALUES(?,?,?,?,?) ON CONFLICT(user) DO UPDATE SET room=excluded.room,session=excluded.session,muted=excluded.muted,expires=excluded.expires",params![uid,rid,sid,if moderator || b["muted"]==true{1}else{0},t+30000])?;let (ice,relay)=crate::transport::ice(uid,t);return Ok(json!({"session":sid,"iceServers":ice,"relay":relay}));},
"voice/resume"|"voice/mute"=>{if u["voiceBlocked"]!=0{return Err(DENY)}let sid=text(&b["session"],1,80)?;let c=call(db,uid,sid,if route=="voice/resume"{t-300000}else{t})?;let r=room(db,uid,c["room"].as_str().ok_or(DB)?)?;dm_check(db,uid,&r)?;if route=="voice/resume"{exec(db,"UPDATE calls SET expires=? WHERE user=? AND session=?",params![t+30000,uid,sid])?;}else{exec(db,"UPDATE calls SET muted=? WHERE user=? AND session=?",params![if b["muted"]==true{1}else{0},uid,sid])?;}},
"voice/leave"=>{exec(db,"DELETE FROM calls WHERE user=? AND session=?",params![uid,text(&b["session"],1,80)?])?;},
"voice/signal"=>{if u["voiceBlocked"]!=0{return Err(DENY)}let sid=text(&b["session"],1,80)?;let target=text(&b["target"],1,80)?;let ts=text(&b["targetSession"],1,80)?;let c=call(db,uid,sid,t)?;let other=call(db,target,ts,t)?;if c["room"]!=other["room"]||target==uid{return Err(OLD)}let rid=c["room"].as_str().ok_or(DB)?;let r=room(db,uid,rid)?;room(db,target,rid)?;dm_check(db,uid,&r)?;if !exists(db,"SELECT 1 FROM users WHERE id=? AND banned=0 AND voiceBlocked=0",[target])?{return Err(DENY)}let signal=b.get("signal").filter(|s|s.is_object()).ok_or(BAD)?.to_string();if signal.encode_utf16().count()>32000{return Err(BAD)}exec(db,"INSERT INTO signals(room,sender,target,targetSession,senderSession,body,created) VALUES(?,?,?,?,?,?,?)",params![rid,uid,target,ts,sid,signal,t])?;exec(db,"DELETE FROM signals WHERE created<?",[t-90000])?;},
r if r.starts_with("admin/")=>return admin::change(db,uid,r,b,t),
_=>return extras::dispatch_extra(db,u,route,b,t)}Ok(json!({"ok":true}))}
fn perform(p:PathBuf,h:HeaderMap,route:String,b:Value)->R<Value>{write_allowed(&h)?;let mut db=writable(&p)?;let t=now();let u=user(&db,&h,t)?;let who=uid(&u)?;let signal=route=="voice/signal";rate(&db,&format!("rust-{}:{who}",if signal{"signal"}else{"write"}),if signal{1200}else{180},60000,t)?;let tx=sql(db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;let u=user(&tx,&h,t)?;let event=events::describe(&tx,uid(&u)?,&route,&b)?;let result=if route.starts_with("push/"){push::manage(&tx,who,&h,&route,&b,t)?}else{dispatch(&tx,&u,&route,&b,t)?};
if route=="voice/join"{push::joined(&tx,who,text(&b["room"],1,80)?,t)?;}
sql(tx.commit())?;
if matches!(route.as_str(),"friends/request"|"messages/send"|"voice/join"|"voice/leave"|"push/test"){push::wake();}events::publish(event);Ok(result)}
pub async fn write(State(p):State<PathBuf>,Path((group,action)):Path<(String,String)>,h:HeaderMap,Json(b):Json<Value>)->Response{task(move||perform(p,h,format!("{group}/{action}"),b)).await}
pub async fn profile(State(p):State<PathBuf>,h:HeaderMap,Json(b):Json<Value>)->Response{task(move||perform(p,h,"profile".into(),b)).await}
pub async fn block(State(p):State<PathBuf>,h:HeaderMap,Json(b):Json<Value>)->Response{task(move||perform(p,h,"block".into(),b)).await}
pub async fn poll(State(p):State<PathBuf>,h:HeaderMap,Query(q):Query<HashMap<String,String>>)->Response{task(move||poll_data(p,h,q)).await}
fn poll_data(p:PathBuf,h:HeaderMap,q:HashMap<String,String>)->R<Value>{if std::env::var("ORBITA_ALLOW_TEST_WRITES").as_deref()!=Ok("YES"){return Err(DENY)}let mut db=writable(&p)?;let t=now();let tx=sql(db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;let u=user(&tx,&h,t)?;if u["voiceBlocked"]!=0{return Err(DENY)}let uid=uid(&u)?;let sid=query(&q,"session")?;let c=one(&tx,"SELECT * FROM calls WHERE user=? AND session=?",params![uid,sid])?.ok_or(OLD)?;
if c["expires"].as_i64().unwrap_or(0)<=t{return Err((S::GONE,"Срок соединения истёк"))}let rid=c["room"].as_str().ok_or(DB)?;let r=room(&tx,uid,rid)?;dm_check(&tx,uid,&r)?;exec(&tx,"UPDATE calls SET expires=? WHERE user=? AND session=?",params![t+30000,uid,sid])?;let peers=sql(rows(&tx,"SELECT c.user,c.session,c.muted,u.admin AS moderator,u.name,u.avatar FROM calls c JOIN users u ON u.id=c.user JOIN rooms r ON r.id=c.room WHERE c.room=? AND c.expires>? AND u.banned=0 AND u.voiceBlocked=0 AND (EXISTS(SELECT 1 FROM members m WHERE m.space=r.space AND m.user=c.user) OR EXISTS(SELECT 1 FROM room_members m WHERE m.room=r.id AND m.user=c.user))",params![rid,t]))?;let signals=sql(rows(&tx,"SELECT * FROM signals WHERE target=? AND targetSession=? AND room=? AND id>? AND created>? ORDER BY id LIMIT 100",params![uid,sid,rid,q.get("after").and_then(|s|s.parse::<i64>().ok()).unwrap_or(0).max(0),t-60000]))?;sql(tx.commit())?;Ok(json!({"peers":peers,"signals":signals}))}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn fixture()->Connection {
        let db=Connection::open_in_memory().unwrap();
        for schema in [include_str!("../schema-reference/0000_stiff_korath.sql"),include_str!("../schema-reference/0001_round_sebastian_shaw.sql"),include_str!("../schema-reference/0002_colorful_firebrand.sql"),include_str!("../schema-reference/0003_cool_skullbuster.sql"),include_str!("../schema-reference/0004_faulty_doctor_octopus.sql"),include_str!("../schema-reference/0005_unknown_smasher.sql"),include_str!("../schema-reference/0006_visibility.sql"),include_str!("../schema-reference/0007_service.sql")] {db.execute_batch(schema).unwrap();}
        db.execute_batch("PRAGMA foreign_keys=ON; INSERT INTO users(id,login,name,created,seen) VALUES('a','alice','Alice',1,1),('b','bob','Bob',1,1); INSERT INTO rooms(id,name,kind,owner,created) VALUES('r','DM','dm','a',1); INSERT INTO room_members(room,user) VALUES('r','a'),('r','b');").unwrap(); db
    }
    fn actor(id:&str)->Value {json!({"id":id,"chatBlocked":0,"voiceBlocked":0})}
    #[test] fn text_and_block(){let db=fixture();let a=actor("a");let b=actor("b");assert_eq!(dispatch(&db,&a,"messages/send",&json!({"room":"r","body":"hello","id":"m"}),2).unwrap()["id"],"m");assert_eq!(room_data(&db,"b","r",3).unwrap()["messages"][0]["body"],"hello");assert!(dispatch(&db,&b,"messages/delete",&json!({"id":"m"}),3).is_err());dispatch(&db,&b,"block",&json!({"target":"a","block":true}),4).unwrap();assert!(dispatch(&db,&a,"messages/send",&json!({"room":"r","body":"blocked"}),5).is_err());}
    #[test] fn private_room(){let db=fixture();assert_eq!(room(&db,"other","r").unwrap_err(),DENY);assert!(room(&db,"a","r").is_ok());}
    #[test] fn voice_signal_sessions(){let db=fixture();let a=actor("a");let b=actor("b");let sa=dispatch(&db,&a,"voice/join",&json!({"room":"r"}),10).unwrap();let sb=dispatch(&db,&b,"voice/join",&json!({"room":"r"}),10).unwrap();let req=json!({"session":sa["session"],"target":"b","targetSession":sb["session"],"signal":{"type":"offer","sdp":"test"}});assert!(dispatch(&db,&a,"voice/signal",&req,11).is_ok());assert!(dispatch(&db,&a,"voice/signal",&req,40000).is_err());}
}
