// The socket carries invalidations. Entity data still passes through its normal ACL.
use super::*;
use axum::extract::ws::{Message,WebSocket,WebSocketUpgrade};
use axum::response::IntoResponse;
use std::sync::{Arc,LazyLock,Mutex};
use tokio::sync::{broadcast,Semaphore};
static BUS:LazyLock<broadcast::Sender<Event>>=LazyLock::new(||broadcast::channel(256).0);
static SLOTS:LazyLock<Arc<Semaphore>>=LazyLock::new(||Arc::new(Semaphore::new(128)));
// Limit recipient queries to users who can actually receive a socket event.
static ONLINE:LazyLock<Mutex<HashMap<String,usize>>>=LazyLock::new(||Mutex::new(HashMap::new()));
struct Registration(String);
impl Registration{
 fn new(id:&str)->Self{let mut map=ONLINE.lock().unwrap_or_else(|e|e.into_inner());*map.entry(id.into()).or_default()+=1;Self(id.into())}
}
impl Drop for Registration{
 fn drop(&mut self){let mut map=ONLINE.lock().unwrap_or_else(|e|e.into_inner());if let Some(n)=map.get_mut(&self.0){*n-=1;if *n==0{map.remove(&self.0);}}}
}
fn audience(db:&Connection,rid:&str)->R<Vec<String>>{
 let connected:Vec<_>=ONLINE.lock().unwrap_or_else(|e|e.into_inner()).keys().cloned().collect();
 let mut stmt=sql(db.prepare("SELECT value FROM json_each(?1) WHERE EXISTS(SELECT 1 FROM room_members m WHERE m.room=?2 AND m.user=value) OR EXISTS(SELECT 1 FROM members m JOIN rooms r ON r.space=m.space WHERE r.id=?2 AND m.user=value) ORDER BY value"))?;
 let rows=sql(stmt.query_map(params![json!(connected).to_string(),rid],|r|r.get::<_,String>(0)))?;
 sql(rows.collect())
}
#[derive(Clone)]
pub(super) struct Event { users:Arc<Vec<String>>, room:Option<String>, kind:&'static str }
pub(super) fn describe(db:&Connection,id:&str,route:&str,b:&Value)->R<Option<Event>> {
 if BUS.receiver_count()==0 || matches!(route,"voice/metrics"|"voice/ice"|"admin/settings"|"admin/monitor"|"admin/reader"|"admin/journal"){return Ok(None)}
 let mut users=vec![id.to_owned()];let mut scope=None;
 if route=="presence/pulse" {
  if !exists(db,"SELECT 1 FROM users u JOIN presence_policy p ON p.id=u.id WHERE u.id=? AND u.seen<? AND NOT coalesce(json_extract(p.policy,'$.online'),0)",params![id,now()-30000])?{return Ok(None)}
  let online:Vec<_>=ONLINE.lock().unwrap_or_else(|e|e.into_inner()).keys().cloned().collect();
  let audience=sql(rows(db,"SELECT value AS peer FROM json_each(?1) WHERE EXISTS(SELECT 1 FROM friends WHERE status='accepted' AND ((sender=?2 AND target=value) OR (target=?2 AND sender=value)))",params![json!(online).to_string(),id]))?;
  return Ok(Some(Event{users:Arc::new(audience.into_iter().filter_map(|v|v["peer"].as_str().map(str::to_owned)).collect()),room:None,kind:"state"}))
 }
 if route=="room/activity"{
  let Some(rid)=b["room"].as_str() else{return Ok(None)};
  room(db,id,rid)?;
  let policy:String=sql(db.query_row("SELECT policy FROM presence_policy WHERE id=?",[id],|r|r.get(0)))?;
  let p:Value=serde_json::from_str(&policy).map_err(|_|DB)?;
  let visited=one(db,"SELECT visited,lastRead FROM room_activity WHERE room=? AND user=?",params![rid,id])?;
  let last=visited.as_ref().and_then(|v|v["visited"].as_i64()).unwrap_or(0);
  let entry=now()-last>15000;
  let read_changed=if p["reads"]!=true{
   if let Some(mid)=b["read"].as_str(){exists(db,"SELECT 1 FROM messages WHERE id=? AND room=? AND created>?",params![mid,rid,visited.as_ref().and_then(|v|v["lastRead"].as_i64()).unwrap_or(0)])?}else{false}
  }else{false};
  if !(b["typing"]==true&&p["typing"]!=true||entry&&(p["active"]!=true||p["entry"]!=true)||read_changed){return Ok(None)}
  let recipients=audience(db,rid)?.into_iter().filter(|peer|peer!=id).collect();
  return Ok(Some(Event{users:Arc::new(recipients),room:Some(rid.into()),kind:"activity"}))
 }
 if route=="admin/user/delete"{
  let target=text(&b["user"],1,80)?;
  let online:Vec<_>=ONLINE.lock().unwrap_or_else(|e|e.into_inner()).keys().cloned().collect();
  let peers=sql(rows(db,"SELECT value AS peer FROM json_each(?1) WHERE value=?2 OR EXISTS(SELECT 1 FROM friends WHERE (sender=?2 AND target=value) OR (target=?2 AND sender=value)) OR EXISTS(SELECT 1 FROM room_members a JOIN room_members b ON a.room=b.room WHERE a.user=?2 AND b.user=value) OR EXISTS(SELECT 1 FROM members a JOIN members b ON a.space=b.space WHERE a.user=?2 AND b.user=value)",params![json!(online).to_string(),target]))?;
  users.extend(peers.into_iter().filter_map(|v|v["peer"].as_str().map(str::to_owned)));users.sort();users.dedup();
  return Ok(Some(Event{users:Arc::new(users),room:None,kind:"state"}))
 }
 let kind=if route.starts_with("messages/") || matches!(route,"voice/join"|"voice/leave"|"voice/mute"|"voice/signal"|"admin/disconnect"){
  scope=if let Some(mid)=b["id"].as_str().filter(|_|route.starts_with("messages/")&&route!="messages/send"){
   sql(db.query_row("SELECT room FROM messages WHERE id=?",[mid],|r|r.get(0)).optional())?
  }else if let Some(r)=b["room"].as_str(){Some(r.to_owned())}else{sql(db.query_row("SELECT room FROM calls WHERE user=?",[id],|r|r.get(0)).optional())?};
  if route=="voice/signal"{if let Some(target)=b["target"].as_str(){users=vec![target.to_owned()]}}
  else if let Some(r)=scope.as_ref(){
   users=audience(db,r)?;
  }
  if route.starts_with("messages/"){"messages"}else{"voice"}
 }else{
  if route.starts_with("friends/")||route=="block"{if let Some(s)=b["target"].as_str(){users.push(s.into())}}
  if route.starts_with("admin/"){if let Some(s)=b["user"].as_str(){users.push(s.into())}}
  if let Some(ids)=b["users"].as_array().filter(|_|matches!(route,"dm/create"|"group/create")){for v in ids{if let Some(s)=v.as_str(){users.push(s.into())}}}
  if route=="rooms/create"{if let Some(space)=b["space"].as_str(){for row in sql(rows(db,"SELECT user FROM members WHERE space=?",[space]))?{if let Some(s)=row["user"].as_str(){users.push(s.into())}}}}
  "state"
 };
 Ok(Some(Event{users:Arc::new(users),room:scope,kind}))
}
pub(super) fn publish(event:Option<Event>){if let Some(e)=event{let _=BUS.send(e);}}
async fn identity(path:PathBuf,h:HeaderMap,scope:Option<String>)->R<String>{
 tokio::task::spawn_blocking(move||{
  let db=sql(open_readonly(&path))?;let u=user(&db,&h,now())?;let id=uid(&u)?;
  if let Some(r)=scope{room(&db,id,&r)?;} Ok(id.into())
 }).await.map_err(|_|DB)?
}
pub async fn upgrade(State(path):State<PathBuf>,h:HeaderMap,ws:WebSocketUpgrade)->Response{
 if let Err((s,e))=write_allowed(&h){return reply(s,json!({"error":e}))}
 let Ok(slot)=SLOTS.clone().try_acquire_owned() else{return reply(S::SERVICE_UNAVAILABLE,json!({"error":"Достигнут лимит подключений"}))};
 let id=match identity(path.clone(),h.clone(),None).await{Ok(id)=>id,Err((s,e))=>return reply(s,json!({"error":e}))};
 ws.max_message_size(40000).max_frame_size(40000).on_upgrade(move|socket|async move{let _slot=slot;serve(socket,path,h,id).await}).into_response()
}
async fn serve(mut socket:WebSocket,path:PathBuf,h:HeaderMap,id:String){
 let _registration=Registration::new(&id);let mut rx=BUS.subscribe();let mut heartbeat=tokio::time::interval(Duration::from_secs(20));
 let mut last_pong=tokio::time::Instant::now();
 loop{
  if crate::runtime::STOPPING.load(std::sync::atomic::Ordering::Acquire){break}
  let msg=tokio::select!{
   recv=socket.recv()=>match recv{Some(Ok(Message::Pong(_)))=>{last_pong=tokio::time::Instant::now();continue},Some(Ok(Message::Ping(p)))=>Message::Pong(p),
    Some(Ok(Message::Text(text)))=>{
     let Ok(v)=serde_json::from_str::<Value>(text.as_str()) else{break};
     let Some(seq)=v["seq"].as_u64() else{break};
     let poll=v["action"]=="voice/poll";if !poll&&v["action"]!="voice/signal"{break}
     let p=path.clone();let headers=h.clone();let body=v["body"].clone();
     let result=tokio::task::spawn_blocking(move||{
      if poll{
       let sid=super::text(&body["session"],1,80)?;
       // Authenticated call polling renews the lease and verifies room access.
       poll_data(p,headers,HashMap::from([("session".into(),sid.into()),("after".into(),body["after"].as_i64().unwrap_or(0).to_string())]))
      }else{perform(p,headers,"voice/signal".into(),body)}
     }).await;
     let reply=match result{Ok(Ok(data))=>json!({"seq":seq,"ok":true,"data":data}),Ok(Err((status,err)))=>json!({"seq":seq,"error":err,"status":status.as_u16()}),Err(_)=>break};
     Message::Text(reply.to_string().into())
    },_=>break},
   _=heartbeat.tick()=>{
    if last_pong.elapsed()>Duration::from_secs(50)||identity(path.clone(),h.clone(),None).await.is_err(){break}
    Message::Ping(Vec::new().into())
   },
   recv=rx.recv()=>match recv{
    Ok(e)=>{if !e.users.contains(&id){continue}
     if identity(path.clone(),h.clone(),e.room.clone()).await.as_deref()!=Ok(id.as_str()){continue}
     Message::Text(json!({"event":e.kind,"room":e.room}).to_string().into())
    },
    Err(broadcast::error::RecvError::Lagged(_))=>Message::Text("{\"event\":\"resync\"}".into()),Err(_)=>break
   }
  };
  if !matches!(tokio::time::timeout(Duration::from_secs(4),socket.send(msg)).await,Ok(Ok(()))){break}
 }
}
pub(crate) fn connections()->usize{128-SLOTS.available_permits()}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]
 fn invisible_activity_and_private_recipients(){
  let _receiver=BUS.subscribe();let _a=Registration::new("a");let _b=Registration::new("b");
  let db=super::super::tests::fixture();
  db.execute_batch("UPDATE users SET admin=1 WHERE id='b'; INSERT INTO visibility(user,allowed,settings) VALUES('b',1,'{\"enabled\":true,\"typing\":true,\"entry\":true,\"active\":true,\"reads\":true}')").unwrap();
  let body=json!({"room":"r","typing":true});
  assert!(describe(&db,"b","room/activity",&body).unwrap().is_none());
  assert!(describe(&db,"outsider","room/activity",&body).is_err());
  let e=describe(&db,"b","messages/send",&json!({"room":"r","body":"hello"})).unwrap().unwrap();
  assert_eq!(&*e.users,&vec!["a".to_string(),"b".to_string()]);
  let e=describe(&db,"b","preferences",&json!({"users":["outsider"]})).unwrap().unwrap();
  assert_eq!(&*e.users,&vec!["b".to_string()]);
 }
}
