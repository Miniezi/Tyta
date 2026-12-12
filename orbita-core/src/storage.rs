use rusqlite::{Connection,TransactionBehavior};
use std::{path::Path,time::Duration};

const BASE: [&str;6]=[
 include_str!("../schema-reference/0000_stiff_korath.sql"),include_str!("../schema-reference/0001_round_sebastian_shaw.sql"),
 include_str!("../schema-reference/0002_colorful_firebrand.sql"),include_str!("../schema-reference/0003_cool_skullbuster.sql"),
 include_str!("../schema-reference/0004_faulty_doctor_octopus.sql"),include_str!("../schema-reference/0005_unknown_smasher.sql")];

pub fn migrate(path:&Path)->rusqlite::Result<()> {
 let mut db=Connection::open(path)?;
 db.busy_timeout(Duration::from_secs(5))?;
 db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
 let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
 let fresh:bool=tx.query_row("SELECT NOT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%')",[],|r|r.get(0))?;
 if fresh {for script in BASE {tx.execute_batch(script)?;}}
 // Reject partially imported snapshots before marking the baseline as present.
 for query in ["SELECT admin,banned,voiceBlocked FROM users","SELECT session FROM calls","SELECT data FROM preferences","SELECT detail FROM audit","SELECT pinned,edited FROM messages","SELECT actor FROM alerts","SELECT senderSession FROM signals"]{tx.prepare(query)?;}
 tx.execute_batch("CREATE TABLE IF NOT EXISTS core_migrations(version INTEGER PRIMARY KEY)")?;
 let version:i64=tx.query_row("SELECT coalesce(max(version),5) FROM core_migrations",[],|r|r.get(0))?;
 if version>8{return Err(rusqlite::Error::InvalidQuery)}
 for (n,script) in [(6,include_str!("../schema-reference/0006_visibility.sql")),(7,include_str!("../schema-reference/0007_service.sql")),(8,include_str!("../schema-reference/0008_google.sql"))]{
  if version<n{tx.execute_batch(script)?;tx.execute("INSERT INTO core_migrations VALUES(?)",[n])?;}
 }
 tx.commit()
}

pub fn appoint(path:&Path,login:&str)->rusqlite::Result<()> {set_owner(path,None,login)}
pub fn set_owner(path:&Path,previous:Option<&str>,login:&str)->rusqlite::Result<()> {
 let mut db=Connection::open(path)?;
 db.execute_batch("PRAGMA foreign_keys=ON")?;
 let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
 let target:String=tx.query_row("SELECT id FROM users WHERE login=? AND banned=0",[login],|r|r.get(0))?;
 if let Some(previous)=previous {
  let old:String=tx.query_row("SELECT c.owner FROM service_config c JOIN users u ON u.id=c.owner WHERE u.login=?",[previous],|r|r.get(0))?;
  if old==target{return Err(rusqlite::Error::InvalidQuery)}
  tx.execute("UPDATE service_config SET owner=? WHERE slot=1",[&target])?;
  tx.execute("UPDATE users SET admin=0 WHERE id=?",[&old])?;
  tx.execute("DELETE FROM sessions WHERE user=?",[&old])?;
  tx.execute("DELETE FROM calls WHERE user=?",[&old])?;
  tx.execute("INSERT INTO audit(actor,action,target,detail,created) VALUES('local-cli','transfer_service_owner',?,?,unixepoch()*1000)",rusqlite::params![target,old])?;
 }else if tx.execute("UPDATE service_config SET owner=? WHERE slot=1 AND owner IS NULL",[&target])?!=1{return Err(rusqlite::Error::InvalidQuery)}
 tx.execute("UPDATE users SET admin=1 WHERE id=?",[&target])?;
 tx.execute("DELETE FROM sessions WHERE user=?",[&target])?;
 if previous.is_none(){tx.execute("INSERT INTO audit(actor,action,target,created) VALUES('local-cli','bootstrap_owner',?,unixepoch()*1000)",[target])?;}
 tx.commit()
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test]
 fn new_database_and_first_account_have_no_owner(){
  let dir=tempfile::tempdir().unwrap();let path=dir.path().join("example.sqlite");
  migrate(&path).unwrap();migrate(&path).unwrap();
  let db=Connection::open(&path).unwrap();
  db.execute_batch("INSERT INTO users(id,name,login,created,seen) VALUES('x','Alice','alice',1,1),('y','Bob','bob',1,1); INSERT INTO sessions(hash,user,expires) VALUES('hash','x',100)").unwrap();
  assert_eq!(db.query_row("SELECT owner FROM service_config",[],|r|r.get::<_,Option<String>>(0)).unwrap(),None);
  appoint(&path,"alice").unwrap();assert!(appoint(&path,"bob").is_err());
  assert_eq!(db.query_row("SELECT COUNT(*) FROM sessions WHERE user='x'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
  assert_eq!(db.query_row("SELECT admin FROM users WHERE id='y'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
 }
}

// Log only error codes and the calling line. SQL text may include account data.
#[track_caller]
pub fn failure(error:rusqlite::Error)->(axum::http::StatusCode,&'static str){
 use axum::http::StatusCode as S;
 use rusqlite::ErrorCode::*;
 let code=error.sqlite_error().map(|e|e.extended_code).unwrap_or(-1);
 let at=std::panic::Location::caller();
 eprintln!("sqlite code={code} at {}:{}",at.file(),at.line());
 match error.sqlite_error_code(){
  Some(DatabaseBusy|DatabaseLocked)=>(S::SERVICE_UNAVAILABLE,"База занята. Повторите через несколько секунд"),
  Some(ReadOnly|PermissionDenied|CannotOpen)=>(S::SERVICE_UNAVAILABLE,"Серверу недоступен файл базы. Проверьте права службы"),
  Some(DiskFull)=>(S::INSUFFICIENT_STORAGE,"На сервере нет места для записи"),
  Some(ConstraintViolation)=>(S::CONFLICT,"Конфликт данных. Обновите страницу и повторите"),
  Some(DatabaseCorrupt|NotADatabase)=>(S::SERVICE_UNAVAILABLE,"Требуется проверка целостности базы"),
  _=>(S::INTERNAL_SERVER_ERROR,"Ошибка хранилища. Код SQLite записан в журнал сервера")
 }
}
pub fn terms(body:&serde_json::Value)->Result<(),(axum::http::StatusCode,&'static str)>{
 if body["terms"]=="2026-12-12"{Ok(())}else{Err((axum::http::StatusCode::BAD_REQUEST,"Обновите страницу и примите пользовательское соглашение"))}
}
pub fn consent(tx:&Connection,id:&str,t:i64)->rusqlite::Result<()>{
 tx.execute("INSERT INTO audit(actor,action,target,detail,created) VALUES(?1,'terms_accepted',?1,'2026-12-12',?2)",rusqlite::params![id,t])?;
 Ok(())
}
