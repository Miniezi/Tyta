use std::{sync::atomic::{AtomicBool,Ordering},time::Duration,path::PathBuf};
use rusqlite::{Connection,OpenFlags};
pub static STOPPING:AtomicBool=AtomicBool::new(false);
pub async fn shutdown(){
 #[cfg(unix)]
 let term=async {
  let mut signal=tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM");
  signal.recv().await;
 };
 #[cfg(not(unix))]
 let term=std::future::pending::<()>();
 let file=async {
  if let Some(path)=std::env::var_os("ORBITA_STOP_FILE"){
   loop{if tokio::fs::metadata(&path).await.is_ok(){break}tokio::time::sleep(Duration::from_secs(1)).await;}
  }else{std::future::pending::<()>().await}
 };
 tokio::select!{_=tokio::signal::ctrl_c()=>{},_=term=>{},_=file=>{}}
 STOPPING.store(true,Ordering::Release);
 eprintln!(r#"{{"event":"shutting_down"}}"#);
}
pub async fn maintain(path:PathBuf){
 loop{
  tokio::time::sleep(Duration::from_secs(300)).await;
  if path.with_file_name(".orbita08-hold").exists(){continue}
  let p=path.clone();
  let result=tokio::task::spawn_blocking(move||->rusqlite::Result<()>{
   let mut db=Connection::open_with_flags(&p,OpenFlags::SQLITE_OPEN_READ_WRITE)?;
   db.busy_timeout(Duration::from_secs(2))?;
   db.execute_batch("PRAGMA foreign_keys=ON")?;
   let tx=db.transaction()?;
   for sql in ["DELETE FROM google_requests WHERE expires<=unixepoch()*1000","DELETE FROM google_proofs WHERE expires<=unixepoch()*1000","DELETE FROM google_used_codes WHERE expires<=unixepoch()*1000","DELETE FROM sessions WHERE expires<=unixepoch()*1000","DELETE FROM attempts WHERE until<=unixepoch()*1000","DELETE FROM signals WHERE created<(unixepoch()-90)*1000","DELETE FROM calls WHERE expires<(unixepoch()-300)*1000","DELETE FROM invites WHERE expires<=unixepoch()*1000"]{tx.execute(sql,[])?;}
   let pending={
    let mut stmt=tx.prepare("SELECT id FROM pending_file_deletions LIMIT 128")?;
    let result=stmt.query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;result
   };
   for key in pending{
    if uuid::Uuid::parse_str(&key).is_ok()&&key.len()==36{
     match std::fs::remove_file(crate::chat::files::directory(&p).join(&key)){Ok(())=>{},Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},Err(_)=>continue}
     tx.execute("DELETE FROM pending_file_deletions WHERE id=?",[key])?;
    }
   }
   tx.commit()
  }).await;
  if !matches!(result,Ok(Ok(()))){eprintln!(r#"{{"event":"maintenance_failed"}}"#)}
 }
}

pub fn resource_snapshot()->serde_json::Value{
 let rss=std::fs::read_to_string("/proc/self/status").ok().and_then(|s|s.lines()
  .find_map(|l|l.strip_prefix("VmRSS:").and_then(|v|v.split_whitespace().next()?.parse::<u64>().ok())));
 serde_json::json!({"pid":std::process::id(),"rssKiB":rss,"webSockets":crate::chat::events::connections()})
}
