use super::reply;
use axum::{extract::{Path, State}, http::{HeaderMap, StatusCode, header}, response::Response, Json};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde_json::{json, Value};
use sha2::{Sha256, Sha512, Digest};
use rand::{rngs::OsRng, RngCore};
use subtle::ConstantTimeEq;
use std::{path::PathBuf, time::{Duration,SystemTime,UNIX_EPOCH}};
use uuid::Uuid;

type ResultAuth = Result<(StatusCode, Value, Option<String>), (StatusCode, &'static str)>;
fn hash(s:&str)->String { format!("{:x}",Sha256::digest(s.as_bytes())) }
pub(crate) fn random()->String { let mut bytes=[0u8;32]; OsRng.fill_bytes(&mut bytes); bytes.iter().map(|b|format!("{b:02x}")).collect::<Vec<_>>().join("") }
pub(crate) fn password(p:&str,salt:&str)->String { let mut out=[0u8;32]; pbkdf2::pbkdf2_hmac::<Sha512>(p.as_bytes(),salt.as_bytes(),100000,&mut out); format!("{}:{}",salt,out.iter().map(|b|format!("{b:02x}")).collect::<Vec<_>>().join("")) }
pub(crate) fn equal(a:&str,b:&str)->bool { bool::from(a.as_bytes().ct_eq(b.as_bytes())) }
fn cookie(t:&str,age:u32)->String { { let secure=if std::env::var("ORBITA_TEST_ORIGIN").as_deref()==Ok("http://127.0.0.1:8793") { "" } else { "; Secure" }; format!("orbita_session={t}; Path=/; HttpOnly{secure}; SameSite=Lax; Max-Age={age}") } }
pub(crate) fn session(db:&Connection,uid:&str,now:i64)->rusqlite::Result<String> { let t=random(); db.execute("INSERT INTO sessions(hash,user,expires) VALUES(?,?,?)",params![hash(&t),uid,now+30*86400000])?; Ok(cookie(&t,30*86400)) }
pub(crate) fn rate(db:&Connection,key:&str,limit:i64,now:i64)->rusqlite::Result<bool> { let n:i64=db.query_row("INSERT INTO attempts(key,count,until) VALUES(?1,1,?2) ON CONFLICT(key) DO UPDATE SET count=CASE WHEN until<?3 THEN 1 ELSE count+1 END,until=CASE WHEN until<?3 THEN excluded.until ELSE until END RETURNING count",params![key,now+900000,now],|r|r.get(0))?; Ok(n<=limit) }
fn run(path:PathBuf,action:String,b:Value,headers:HeaderMap)->ResultAuth {
    let bad=(StatusCode::BAD_REQUEST,"Некорректный запрос");
    let denied=(StatusCode::UNAUTHORIZED,"Неверный логин или пароль");
    let expected=std::env::var("ORBITA_TEST_ORIGIN").map_err(|_|(StatusCode::SERVICE_UNAVAILABLE,"Тестовая запись не включена"))?;
    if headers.get("origin").and_then(|v|v.to_str().ok())!=Some(expected.as_str()) { return Err((StatusCode::FORBIDDEN,"Недопустимый источник запроса")); }
    if std::env::var("ORBITA_ALLOW_TEST_WRITES").as_deref()!=Ok("YES") {return Err((StatusCode::SERVICE_UNAVAILABLE,"Тестовая запись не включена"));}
    let mut db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(crate::storage::failure)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(crate::storage::failure)?;
    db.execute_batch("PRAGMA foreign_keys=ON").map_err(crate::storage::failure)?;
    let now=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
    if action=="logout" {
        let t=headers.get("cookie").and_then(|v|v.to_str().ok()).unwrap_or_default().split(';').map(str::trim).find_map(|s|s.strip_prefix("orbita_session=")).unwrap_or_default();
        let tx=db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(crate::storage::failure)?;
        let uid:Option<String>=tx.query_row("SELECT u.id FROM sessions s JOIN users u ON u.id=s.user WHERE s.hash=? AND s.expires>? AND u.banned=0",params![hash(t),now],|r|r.get(0)).optional().map_err(crate::storage::failure)?;
        let uid=uid.ok_or(denied)?;
        tx.execute("DELETE FROM sessions WHERE hash=?",[hash(t)]).map_err(crate::storage::failure)?;
        tx.execute("DELETE FROM calls WHERE user=?",[uid]).map_err(crate::storage::failure)?;
        tx.commit().map_err(crate::storage::failure)?;
        return Ok((StatusCode::OK,json!({"ok":true}),Some(cookie("",0))));
    }
    if !matches!(action.as_str(),"login"|"register"|"recover") {return Err((StatusCode::NOT_FOUND,"Метод не поддерживается"));}
    let login=b["login"].as_str().ok_or(bad)?.trim().to_ascii_lowercase();
    if !(3..=24).contains(&login.len()) || !login.bytes().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||c==b'_') {return Err(bad);}
    let p=b["password"].as_str().ok_or(bad)?; let len=p.encode_utf16().count();
    if !(1..=128).contains(&len) {return Err(bad);}
    // Global test limiter intentionally does not trust spoofable forwarding headers.
    if !rate(&db,"rust-test-global",40,now).map_err(crate::storage::failure)? || !rate(&db,&format!("auth:{login}"),12,now).map_err(crate::storage::failure)? {return Err((StatusCode::TOO_MANY_REQUESTS,"Слишком много попыток. Попробуйте позже."));}
    let tx=db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(crate::storage::failure)?;
    let u:Option<(String,Option<String>,Option<String>,i64,i64)>=tx.query_row("SELECT id,password,recovery,admin,banned FROM users WHERE login=?",[&login],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional().map_err(crate::storage::failure)?;
    let (uid,status,body)=if action=="register" {
        crate::storage::terms(&b)?;
        if len<5 {return Err(bad);} if login=="graph"||u.is_some(){return Err((StatusCode::CONFLICT,"Этот логин уже занят или зарезервирован"));}
        let name=b["name"].as_str().filter(|s|!s.is_empty()).unwrap_or(&login).trim(); if !(1..=32).contains(&name.encode_utf16().count()){return Err(bad);}
        let uid=Uuid::new_v4().to_string(); let recovery=random()[..32].to_owned();
        tx.execute("INSERT INTO users(id,login,name,password,recovery,created,seen) VALUES(?,?,?,?,?,?,?)",params![uid,login,name,password(p,&random()),hash(&recovery),now,now]).map_err(crate::storage::failure)?;
        crate::storage::consent(&tx,&uid,now).map_err(crate::storage::failure)?;
        (uid,StatusCode::CREATED,json!({"recovery":recovery}))
    } else {
        if u.as_ref().is_some_and(|x|x.4!=0){return Err((StatusCode::FORBIDDEN,"Аккаунт заблокирован администратором"));}
        if len<5 && !u.as_ref().is_some_and(|x|x.3!=0){return Err(bad);}
        if action=="recover" {
            let (uid,_,old,_,_)=u.ok_or(denied)?; let raw=b["recovery"].as_str().unwrap_or_default().chars().filter(|c|!c.is_whitespace()).collect::<String>(); let rh=hash(&raw);
            if !old.as_ref().is_some_and(|s|equal(s,&rh)){return Err(denied);}
            let recovery=random()[..32].to_owned();
            tx.execute("UPDATE users SET password=?,recovery=? WHERE id=? AND recovery=?",params![password(p,&random()),hash(&recovery),uid,rh]).map_err(crate::storage::failure)?;
            tx.execute("DELETE FROM sessions WHERE user=?",[&uid]).map_err(crate::storage::failure)?;
            (uid,StatusCode::OK,json!({"recovery":recovery}))
        } else {
            let stored=u.as_ref().and_then(|x|x.1.as_deref()); let salt=stored.and_then(|s|s.split_once(':').map(|x|x.0)).unwrap_or("dummy-constant-salt");
            let calculated=password(p,salt); if !stored.is_some_and(|s|equal(s,&calculated)){return Err(denied);}
            (u.ok_or(denied)?.0,StatusCode::OK,json!({"ok":true}))
        }
    };
    let c=session(&tx,&uid,now).map_err(crate::storage::failure)?; tx.commit().map_err(crate::storage::failure)?; Ok((status,body,Some(c)))
}
pub async fn config()->Response {reply(StatusCode::OK,json!({"google":crate::google::status()=="Настроен"}))}
pub async fn handle(State(path):State<PathBuf>,Path(action):Path<String>,headers:HeaderMap,body:Result<Json<Value>,axum::extract::rejection::JsonRejection>)->Response {
    let b=match body {Ok(Json(b))=>b,Err(_) if action=="logout"=>json!({}),Err(e)=>return reply(e.status(),json!({"error":"Некорректный JSON"}))};
    match tokio::task::spawn_blocking(move||run(path,action,b,headers)).await {
        Ok(Ok((status,body,c)))=>{let mut r=reply(status,body);if let Some(c)=c {if let Ok(v)=c.parse(){r.headers_mut().insert(header::SET_COOKIE,v);}}r},
        Ok(Err((s,e)))=>reply(s,json!({"error":e})),_=>reply(StatusCode::INTERNAL_SERVER_ERROR,json!({"error":"Внутренняя ошибка"}))
    }
}

#[cfg(test)]
mod tests { use super::*; #[test] fn password_compatibility(){ assert_eq!(password("test-password","test-salt"),"test-salt:1cdaca519e31afbba584c65f3119fbc7c2436a928583b31faac73a1ca5daa541"); } }
