use super::{open_readonly, reply};
use axum::{extract::State, http::{HeaderMap, StatusCode}, response::Response};
use rusqlite::{Connection, Params, types::ValueRef};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

pub(crate) fn rows(db: &Connection, sql: &str, params: impl Params) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = db.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let result = stmt.query_map(params, |row| {
        let mut obj = Map::new();
        for (i, name) in names.iter().enumerate() {
            let val = match row.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(n) => json!(n),
                ValueRef::Real(n) => json!(n),
                ValueRef::Text(s) => json!(String::from_utf8_lossy(s)),
                ValueRef::Blob(_) => return Err(rusqlite::Error::InvalidColumnType(i,name.clone(),rusqlite::types::Type::Blob)),
            };
            obj.insert(name.clone(), val);
        }
        Ok(Value::Object(obj))
    })?;
    result.collect()
}
pub(crate) fn token(headers: &HeaderMap) -> String {
    headers.get("cookie").and_then(|v| v.to_str().ok()).unwrap_or_default()
        .split(';').map(str::trim).find_map(|s| s.strip_prefix("orbita_session="))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or_default().to_owned()
}
pub(crate) fn hash(s: &str) -> String { format!("{:x}", Sha256::digest(s.as_bytes())) }
fn load(db: &Connection, session: &str, now: i64) -> rusqlite::Result<(StatusCode, Value)> {
    if session.is_empty() { return Ok((StatusCode::OK,json!({"me":null}))); }
    let users = rows(db, "SELECT u.id,u.login,u.name,u.avatar,u.bio,u.seen,u.google,u.password IS NOT NULL hasPassword,(SELECT needs_login FROM external_accounts WHERE user=u.id) needsLogin,(SELECT picture FROM external_accounts WHERE user=u.id) googlePicture,u.admin,u.chatBlocked,u.voiceBlocked,u.banned FROM users u JOIN sessions s ON s.user=u.id WHERE s.hash=? AND s.expires>?", rusqlite::params![hash(session),now])?;
    let Some(u) = users.first() else { return Ok((StatusCode::OK,json!({"me":null}))); };
    if u["banned"].as_i64().unwrap_or(0)!=0 { return Ok((StatusCode::FORBIDDEN,json!({"error":"Аккаунт заблокирован администратором"}))); }
    let uid = u["id"].as_str().ok_or(rusqlite::Error::InvalidQuery)?;
    let invisible:bool=db.query_row("SELECT policy<>'{}' FROM presence_policy WHERE id=?",[uid],|r|r.get(0))?;
    let owner:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM service_config WHERE owner=?)",[uid],|r|r.get(0))?;
    let me = json!({"hasPassword":u["hasPassword"]==1,"needsLogin":u["needsLogin"]==1,"googlePicture":u["googlePicture"],"owner":owner,"invisible":invisible,"id":u["id"],"login":u["login"],"name":u["name"],"avatar":u["avatar"],"bio":u["bio"],"seen":u["seen"],"google":u["google"].as_str().is_some_and(|s| !s.is_empty()),"admin":u["admin"].as_i64().unwrap_or(0)!=0,"chatBlocked":u["chatBlocked"].as_i64().unwrap_or(0)!=0,"voiceBlocked":u["voiceBlocked"].as_i64().unwrap_or(0)!=0});
    let spaces = rows(db, r#"SELECT s.*,m.role FROM spaces s JOIN members m ON m.space=s.id WHERE m.user=? ORDER BY s.created"#, rusqlite::params![uid])?;
    let rooms = rows(db, r#"SELECT DISTINCT r.*,CASE WHEN r.kind='dm' THEN coalesce((SELECT name FROM users WHERE id=(SELECT user FROM room_members WHERE room=r.id AND user<>? LIMIT 1)), 'Удалённый аккаунт') ELSE r.name END AS label FROM rooms r LEFT JOIN members m ON m.space=r.space AND m.user=? LEFT JOIN room_members rm ON rm.room=r.id AND rm.user=? WHERE m.user IS NOT NULL OR rm.user IS NOT NULL ORDER BY r.created"#, rusqlite::params![uid,uid,uid])?;
    let friends = rows(db, r#"SELECT u.id,u.login,u.name,u.avatar,CASE WHEN json_extract((SELECT policy FROM presence_policy WHERE id=u.id),'$.lastSeen') OR (json_extract((SELECT policy FROM presence_policy WHERE id=u.id),'$.online') AND u.seen>CAST(strftime('%s','now') AS INTEGER)*1000-30000) THEN NULL ELSE u.seen END AS seen, CASE WHEN json_extract((SELECT policy FROM presence_policy WHERE id=u.id),'$.online') THEN 0 ELSE u.seen>CAST(strftime('%s','now') AS INTEGER)*1000-30000 END AS online FROM friends f JOIN users u ON u.id=CASE WHEN f.sender=? THEN f.target ELSE f.sender END WHERE (f.sender=? OR f.target=?) AND f.status='accepted'"#, rusqlite::params![uid,uid,uid])?;
    let pending = rows(db, r#"SELECT f.sender,f.target,f.created,u.id,u.login,u.name,u.avatar FROM friends f JOIN users u ON u.id=CASE WHEN f.sender=? THEN f.target ELSE f.sender END WHERE (f.sender=? OR f.target=?) AND f.status='pending'"#, rusqlite::params![uid,uid,uid])?;
    let blocked = rows(db, r#"SELECT u.id,u.name,u.login,u.avatar FROM blocks b JOIN users u ON u.id=b.target WHERE b.user=?"#, rusqlite::params![uid])?;
    let voices = rows(db, r#"SELECT c.user,c.room,c.muted,u.admin AS moderator,u.name,u.avatar FROM calls c JOIN users u ON u.id=c.user JOIN rooms r ON r.id=c.room LEFT JOIN members m ON m.space=r.space AND m.user=? LEFT JOIN room_members rm ON rm.room=r.id AND rm.user=? WHERE c.expires>? AND (m.user IS NOT NULL OR rm.user IS NOT NULL)"#, rusqlite::params![uid,uid,now])?;
    Ok((StatusCode::OK,json!({"me":me,"spaces":spaces,"rooms":rooms,"friends":friends,"pending":pending,"blocked":blocked,"voices":voices})))
}
pub async fn state(State(path): State<PathBuf>, headers: HeaderMap) -> Response {
    let session = token(&headers);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
    match tokio::task::spawn_blocking(move || {
        let mut db = open_readonly(&path)?;
        let tx = db.transaction()?;
        load(&tx, &session, now)
    }).await {
        Ok(Ok((status, data))) => reply(status,data),
        _ => reply(StatusCode::SERVICE_UNAVAILABLE,json!({"error":"База недоступна"})),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_permissions() {
        let db=Connection::open_in_memory().unwrap();
        for sql in [include_str!("../schema-reference/0000_stiff_korath.sql"),include_str!("../schema-reference/0001_round_sebastian_shaw.sql"),include_str!("../schema-reference/0002_colorful_firebrand.sql"),include_str!("../schema-reference/0003_cool_skullbuster.sql"),include_str!("../schema-reference/0004_faulty_doctor_octopus.sql"),include_str!("../schema-reference/0005_unknown_smasher.sql"),include_str!("../schema-reference/0006_visibility.sql"),include_str!("../schema-reference/0007_service.sql"),include_str!("../schema-reference/0008_google.sql")] { db.execute_batch(sql).unwrap(); }
        db.execute_batch("INSERT INTO users(id,login,name,created,seen) VALUES('a','alice','Alice',1,1),('b','bob','Bob',1,1); INSERT INTO spaces(id,name,owner,created) VALUES('s','Private','b',1); INSERT INTO members(space,user,role) VALUES('s','b','owner'); INSERT INTO rooms(id,space,name,kind,owner,created) VALUES('r','s','Private room','text','b',1);").unwrap();
        let t="a".repeat(64);
        db.execute("INSERT INTO sessions(hash,user,expires) VALUES(?,'a',100)",[hash(&t)]).unwrap();
        assert_eq!(load(&db,"",1).unwrap().1,json!({"me":null}));
        let (status,v)=load(&db,&t,1).unwrap();
        assert_eq!(status,StatusCode::OK); assert_eq!(v["me"]["id"],"a"); assert_eq!(v["rooms"],json!([])); assert!(v["me"].get("password").is_none());
        assert_eq!(load(&db,&t,100).unwrap().1,json!({"me":null}));
        db.execute("UPDATE users SET banned=1 WHERE id='a'",[]).unwrap();
        assert_eq!(load(&db,&t,1).unwrap().0,StatusCode::FORBIDDEN);
    }
}
