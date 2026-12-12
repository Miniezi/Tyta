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
    let devices=one(&tx,"SELECT count(*) total,count(CASE WHEN d.endpoint LIKE 'fcm:%' THEN 1 END) android,count(CASE WHEN d.lastAck>?1-86400000 THEN 1 END) recent FROM push_devices d JOIN sessions s ON s.hash=d.session AND s.user=d.user WHERE s.expires>?1",[now()])?.ok_or(DB)?;
    Ok(json!({"devices":devices,"firebase":fcm::config().is_some(),"webPush":push::key().is_some(),"googleOAuth":crate::google::status(),"resources":crate::runtime::resource_snapshot(),"counts":counts,"calls":calls["calls"],"network":{"turnConfigured":crate::transport::ice(id,now()).1,"missing":["ORBITA_TURN_URLS","ORBITA_TURN_SECRET"]}}))
   },
   "list"=>{
    let term=q.get("q").map(String::as_str).unwrap_or("");if term.len()>256{return Err(BAD)}
    let offset=q.get("offset").and_then(|s|s.parse::<i64>().ok()).unwrap_or(0).clamp(0,1_000_000);
    let kind=query(&q,"kind")?;
    let stmt=match kind{
     "users"=>"SELECT u.id,u.name,u.login,u.admin,u.banned,u.voiceBlocked,u.chatBlocked,EXISTS(SELECT 1 FROM service_config WHERE owner=u.id) owner FROM users u WHERE (instr(lower(u.name),lower(?1)) OR instr(u.login,lower(?1))) AND ?2 IS NOT NULL AND (?4='' OR (?4='banned' AND u.banned=1) OR (?4='admins' AND u.admin=1) OR (?4='chat' AND u.chatBlocked=1) OR (?4='voice' AND u.voiceBlocked=1)) ORDER BY u.login LIMIT 100 OFFSET ?3",
     "spaces"=>"SELECT s.id,s.name,u.name ownerName,(SELECT count(*) FROM members WHERE space=s.id) memberCount FROM spaces s JOIN users u ON u.id=s.owner JOIN members m ON m.space=s.id AND m.user=?2 WHERE instr(lower(s.name),lower(?1)) ORDER BY s.name,s.id LIMIT 100 OFFSET ?3",
     "rooms"=>"SELECT r.id,r.name,r.kind,r.space,s.name spaceName,(SELECT count(*) FROM messages WHERE room=r.id) messageCount FROM rooms r LEFT JOIN spaces s ON s.id=r.space WHERE (EXISTS(SELECT 1 FROM members m WHERE m.space=r.space AND m.user=?2) OR EXISTS(SELECT 1 FROM room_members m WHERE m.room=r.id AND m.user=?2)) AND instr(lower(r.name||' '||coalesce(s.name,'')),lower(?1)) ORDER BY r.name,r.id LIMIT 100 OFFSET ?3",
     _=>return Err(BAD)};
    let items=if kind=="users"{sql(rows(&tx,stmt,params![term,id,offset,q.get("filter").map(String::as_str).unwrap_or("")]))?}else{sql(rows(&tx,stmt,params![term,id,offset]))?};
    Ok(json!({"items":items}))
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
 if route=="admin/user/delete"{return delete_account(db,id,b,t)}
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

// Called inside perform's IMMEDIATE transaction: failure rolls back every mutation.
fn delete_account(db:&Connection,actor:&str,b:&Value,t:i64)->R<Value>{
 visibility::administrator(db,actor)?;
 let target=text(&b["user"],1,80)?;
 if target==actor||visibility::owner(db,target)?{return Err(DENY)}
 let row=one(db,"SELECT login,admin FROM users WHERE id=?",[target])?.ok_or(GONE)?;
 if row["admin"]==1&&!visibility::owner(db,actor)?{return Err(DENY)}
 if b["confirm"]!=true||b["login"]!=row["login"]{return Err(BAD)}
 if exists(db,"SELECT 1 FROM spaces WHERE owner=?",[target])?{return Err((S::CONFLICT,"Сначала передайте владение сообществами или удалите их"))}
 // Do not silently erase other participants' messages or add new members to private rooms.
 let owned=sql(rows(db,"SELECT id,space FROM rooms WHERE owner=?",[target]))?;
 let mut empty=Vec::new();
 for r in owned {
  let rid=r["id"].as_str().ok_or(DB)?;
  let next:Option<String>=if let Some(space)=r["space"].as_str(){
   sql(db.query_row("SELECT owner FROM spaces WHERE id=?",[space],|r|r.get(0)).optional())?
  }else{
   sql(db.query_row("SELECT m.user FROM room_members m JOIN users u ON u.id=m.user WHERE m.room=?1 AND m.user<>?2 AND u.banned=0 ORDER BY u.created,u.id LIMIT 1",params![rid,target],|r|r.get(0)).optional())?
  };
  if let Some(next)=next {exec(db,"UPDATE rooms SET owner=? WHERE id=?",params![next,rid])?;}
  else {
   if exists(db,"SELECT 1 FROM room_members WHERE room=?1 AND user<>?2 UNION ALL SELECT 1 FROM messages WHERE room=?1 AND user<>?2 UNION ALL SELECT 1 FROM files WHERE room=?1 AND user<>?2",params![rid,target])?{return Err((S::CONFLICT,"Сначала передайте владение оставшейся группой"))}
   empty.push(rid.to_owned());
  }
 }
 // A remaining participant may read their DM history, but cannot call or send to a deleted account.
 exec(db,"DELETE FROM calls WHERE room IN(SELECT r.id FROM rooms r JOIN room_members m ON m.room=r.id WHERE r.kind='dm' AND m.user=?)",[target])?;
 exec(db,"DELETE FROM signals WHERE room IN(SELECT r.id FROM rooms r JOIN room_members m ON m.room=r.id WHERE r.kind='dm' AND m.user=?)",[target])?;
 exec(db,"UPDATE rooms SET directKey=NULL WHERE kind='dm' AND id IN(SELECT room FROM room_members WHERE user=?)",[target])?;
 for q in [
  "DELETE FROM calls WHERE user=?1","DELETE FROM signals WHERE sender=?1 OR target=?1",
  "DELETE FROM push_devices WHERE user=?1","DELETE FROM sessions WHERE user=?1",
  "DELETE FROM oauth WHERE user=?1","DELETE FROM external_accounts WHERE user=?1",
  "DELETE FROM alerts WHERE user=?1 OR actor=?1","DELETE FROM reactions WHERE user=?1",
  "UPDATE messages SET reply=NULL WHERE reply IN(SELECT id FROM messages WHERE user=?1)",
  "DELETE FROM messages WHERE user=?1",
  "UPDATE messages SET file=NULL WHERE file IN(SELECT id FROM files WHERE user=?1)",
  "UPDATE users SET avatar=NULL WHERE avatar IN(SELECT id FROM files WHERE user=?1)",
  "DELETE FROM files WHERE user=?1","DELETE FROM friends WHERE sender=?1 OR target=?1",
  "DELETE FROM blocks WHERE user=?1 OR target=?1","DELETE FROM preferences WHERE user=?1",
  "DELETE FROM room_activity WHERE user=?1","DELETE FROM visibility WHERE user=?1",
  "DELETE FROM room_members WHERE user=?1","DELETE FROM members WHERE user=?1"
 ]{exec(db,q,[target])?;}
 for rid in empty {clear(db,&rid,true)?;}
 if exec(db,"DELETE FROM users WHERE id=?",[target])?!=1{return Err(GONE)}
 visibility::audit(db,actor,"delete_account",target,"",t)?;
 Ok(json!({"ok":true}))
}

#[cfg(test)]
mod account_deletion_tests{
 use super::*;
 #[test]
 fn permissions_cleanup_and_preservation(){
  let dir=tempfile::tempdir().unwrap();let path=dir.path().join("test.sqlite");crate::storage::migrate(&path).unwrap();
  let mut db=Connection::open(path).unwrap();
  db.execute_batch("PRAGMA foreign_keys=ON; INSERT INTO users(id,login,name,admin,created,seen) VALUES('o','owner','Owner',1,1,1),('a','admin','Admin',1,1,1),('u','member','Member',0,1,1),('v','visitor','Visitor',0,1,1); UPDATE service_config SET owner='o'; INSERT INTO rooms(id,name,kind,owner,created,directKey) VALUES('r','DM','dm','u',1,'u:v'); INSERT INTO room_members VALUES('r','u'),('r','v'); INSERT INTO messages(id,room,user,body,created) VALUES('m','r','u','private',1),('n','r','v','keep',2); INSERT INTO sessions VALUES('session','u',9999999999999); INSERT INTO external_accounts(provider,subject,user) VALUES('google','sub','u');").unwrap();
  let b=json!({"user":"u","login":"member","confirm":true});
  assert_eq!(delete_account(&db,"v",&b,1).unwrap_err().0,S::FORBIDDEN);
  assert_eq!(delete_account(&db,"a",&json!({"user":"o","login":"owner","confirm":true}),1).unwrap_err().0,S::FORBIDDEN);
  assert_eq!(delete_account(&db,"a",&json!({"user":"a","login":"admin","confirm":true}),1).unwrap_err().0,S::FORBIDDEN);
  assert_eq!(delete_account(&db,"o",&json!({"user":"a","login":"admin","confirm":false}),1).unwrap_err().0,S::BAD_REQUEST);
  {let tx=db.transaction().unwrap();delete_account(&tx,"a",&b,1).unwrap();tx.commit().unwrap();}
  assert!(!exists(&db,"SELECT 1 FROM users WHERE id='u'",[]).unwrap());
  assert!(!exists(&db,"SELECT 1 FROM sessions WHERE user='u'",[]).unwrap());
  assert!(!exists(&db,"SELECT 1 FROM external_accounts WHERE user='u'",[]).unwrap());
  assert!(!exists(&db,"SELECT 1 FROM messages WHERE id='m'",[]).unwrap());
  assert!(exists(&db,"SELECT 1 FROM messages WHERE id='n'",[]).unwrap());
  assert!(exists(&db,"SELECT 1 FROM rooms WHERE id='r' AND owner='v' AND directKey IS NULL",[]).unwrap());
  assert!(exists(&db,"SELECT 1 FROM audit WHERE action='delete_account' AND target='u'",[]).unwrap());
  assert!(!exists(&db,"PRAGMA foreign_key_check",[]).unwrap());
  {let tx=db.transaction().unwrap();delete_account(&tx,"o",&json!({"user":"a","login":"admin","confirm":true}),2).unwrap();tx.commit().unwrap();}
  assert!(!exists(&db,"SELECT 1 FROM users WHERE id='a'",[]).unwrap());
 }
}
