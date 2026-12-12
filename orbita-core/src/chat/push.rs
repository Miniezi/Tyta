// Web Push wakes the browser without a payload. Only the device capability
// can read the inbox, with membership and privacy checked again on retrieval.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B, Engine};
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::{
        mpsc::{sync_channel, SyncSender},
        OnceLock,
    },
};

static WAKE: OnceLock<SyncSender<()>> = OnceLock::new();
pub fn wake() {
    if let Some(tx) = WAKE.get() {
        let _ = tx.try_send(());
    }
}
pub(super) fn key() -> Option<SigningKey> {
    SigningKey::from_slice(&B.decode(std::env::var("ORBITA_VAPID_PRIVATE").ok()?).ok()?).ok()
}
fn public(k: &SigningKey) -> String {
    B.encode(k.verifying_key().to_encoded_point(false).as_bytes())
}
fn audience(endpoint: &str) -> R<String> {
    let u = url::Url::parse(endpoint).map_err(|_| BAD)?;
    let host = u.host_str().ok_or(BAD)?;
    if !matches!(
        host,
        "fcm.googleapis.com" | "updates.push.services.mozilla.com" | "web.push.apple.com"
    ) || !endpoint.starts_with(&format!("https://{host}/"))
        || u.fragment().is_some()
        || u.path().len() < 2
        || !endpoint
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\' | b'{' | b'}' | b'[' | b']'))
    {
        return Err(BAD);
    }
    Ok(u.origin().ascii_serialization())
}
fn send(endpoint: &str, k: &SigningKey) -> Option<u16> {
    let aud = audience(endpoint).ok()?;
    let claims = json!({"aud":aud,"exp":now()/1000+3600,"sub":"https://orbita-chat.duckdns.org/"});
    let input = format!(
        "{}.{}",
        B.encode(br#"{"typ":"JWT","alg":"ES256"}"#),
        B.encode(claims.to_string())
    );
    let sig: Signature = k.sign(input.as_bytes());
    // No endpoint or signing material on argv. No redirects, user curlrc or shell.
    let cfg = format!(
        "url = \"{endpoint}\"\nheader = \"Authorization: vapid t={input}.{}, k={}\"\n",
        B.encode(sig.to_bytes()),
        public(k)
    );
    let mut child = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "--silent",
            "--globoff",
            "--proto",
            "=https",
            "--max-time",
            "6",
            "--output",
            "/dev/null",
            "--write-out",
            "%{http_code}",
            "-H",
            "TTL: 90",
            "-H",
            "Urgency: high",
            "-X",
            "POST",
            "-H",
            "Content-Length: 0",
            "--config",
            "-",
        ])
        .env_remove("ORBITA_VAPID_PRIVATE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let written = child.stdin.take()?.write_all(cfg.as_bytes());
    let out = child.wait_with_output().ok()?;
    written.ok()?;
    if !out.status.success() {
        return None;
    }
    std::str::from_utf8(&out.stdout).ok()?.parse().ok()
}
pub async fn config() -> Response {
    let pk = WAKE.get().and_then(|_| key()).map(|k| public(&k));
    reply(
        S::OK,
        json!({"enabled":pk.is_some(),"publicKey":pk,"android":fcm::config()}),
    )
}
pub(super) fn manage(
    db: &Connection,
    u: &str,
    h: &HeaderMap,
    route: &str,
    b: &Value,
    t: i64,
) -> R<Value> {
    let sid = hash(&token(h));
    let ep = b["endpoint"].as_str().unwrap_or("");
    let devices = sql(rows(
        db,
        "SELECT id,lastAck,endpoint=? AND session=? AS current FROM push_devices WHERE user=?",
        params![ep, sid, u],
    ))?;
    if route == "push/status" {
        let prefs = extras::stored(db, u)?;
        let d=one(db,"SELECT lastTestAck FROM push_devices WHERE user=? AND session=? AND endpoint=? AND token=?",params![u,sid,ep,hash(b["token"].as_str().unwrap_or(""))])?;
        let mut list = devices;
        for x in &mut list {
            x["current"] = json!(x["current"] == 1)
        }
        return Ok(
            json!({"active":d.is_some()&&WAKE.get().is_some(),"devices":list,"lastTestAck":d.map(|v|v["lastTestAck"].clone()),"dnd":prefs["dnd"],"accountEnabled":prefs["desktop"]==true}),
        );
    }
    let ep = text(&b["endpoint"], 1, 2048)?;
    if route == "push/unsubscribe" {
        exec(
            db,
            "DELETE FROM push_devices WHERE endpoint=? AND session=? AND user=?",
            params![ep, sid, u],
        )?;
        return Ok(json!({}));
    }
    if WAKE.get().is_none() {
        return Err((S::SERVICE_UNAVAILABLE, "Push не настроен"));
    }
    if let Some(token) = ep.strip_prefix("fcm:") {
        if !fcm::token(token) {
            return Err(BAD);
        }
        if fcm::config().is_none() {
            return Err((S::SERVICE_UNAVAILABLE, "Firebase не настроен"));
        }
    } else {
        audience(ep)?;
        if !cfg!(test) && key().is_none() {
            return Err((S::SERVICE_UNAVAILABLE, "VAPID не настроен"));
        }
    }
    match route {
        "push/subscribe" => {
            rate(db, &format!("push-sub:{u}"), 12, 60000, t)?;
            exec(
                db,
                "DELETE FROM push_devices WHERE endpoint=? AND user=? AND session=?",
                params![ep, u, sid],
            )?;
            if exists(db, "SELECT 1 FROM push_devices WHERE endpoint=?", [ep])?
                || exists(
                    db,
                    "SELECT 1 FROM push_devices WHERE user=? GROUP BY user HAVING count(*)>=10",
                    [u],
                )?
            {
                return Err(OLD);
            }
            let secret = format!("{}{}", id(), id());
            exec(db,"INSERT INTO push_devices(id,user,session,endpoint,token,created,cursor,sent) SELECT ?,?,?,?,?,?,coalesce(max(id),0),coalesce(max(id),0) FROM alerts WHERE user=?",params![id(),u,sid,ep,hash(&secret),t,u])?;
            Ok(json!({"token":secret}))
        }
        "push/test" => {
            rate(db, &format!("push-test:{u}"), 3, 60000, t)?;
            if exec(
                db,
                "UPDATE push_devices SET test=? WHERE user=? AND session=? AND endpoint=?",
                params![-t, u, sid, ep],
            )? != 1
            {
                return Err(GONE);
            }
            Ok(json!({"test":t}))
        }
        _ => Err(GONE),
    }
}
const LIVE:&str=" FROM push_devices d JOIN sessions s ON s.hash=d.session AND s.user=d.user JOIN users u ON u.id=d.user WHERE u.banned=0 AND s.expires>?1 ";
fn items(db: &Connection, u: &str, cursor: i64) -> R<(i64, Vec<Value>)> {
    let p = extras::stored(db, u)?;
    let data=sql(rows(db,"SELECT a.*,m.body,r.kind AS roomKind,u.login FROM alerts a JOIN users u ON u.id=a.user LEFT JOIN messages m ON m.id=a.message LEFT JOIN rooms r ON r.id=a.room WHERE a.user=? AND a.id>? ORDER BY a.id DESC LIMIT 100",params![u,cursor]))?;
    let max = data
        .first()
        .and_then(|a| a["id"].as_i64())
        .unwrap_or(cursor);
    let mut out = vec![];
    if p["desktop"] != true || p["dnd"] == true {
        return Ok((max, out));
    }
    for a in data {
        let actor = a["actor"].as_str().ok_or(DB)?;
        if a["seen"] == 1
            || a["created"].as_i64().unwrap_or(0) < now() - 300000
            || blocked(db, u, actor)?
        {
            continue;
        }
        let rid = a["room"].as_str().unwrap_or("");
        if !rid.is_empty() && room(db, u, rid).is_err() {
            continue;
        }
        if ["mutedUsers", "mutedRooms"].iter().any(|&field| {
            p[field].as_array().is_some_and(|xs| {
                xs.contains(if field == "mutedUsers" {
                    &a["actor"]
                } else {
                    &a["room"]
                })
            })
        }) {
            continue;
        }
        let body = a["body"].as_str().unwrap_or("");
        let mention = body.split_whitespace().any(|w| {
            w.trim_end_matches(['.', ',', '!', '?', ':'])
                .strip_prefix('@')
                .is_some_and(|v| v.eq_ignore_ascii_case(a["login"].as_str().unwrap_or("")))
        });
        let title = match a["kind"].as_str() {
            Some("friend") if p["friend"] != false => "Заявка в друзья",
            Some("call") if a["created"].as_i64().unwrap_or(0) > now() - 30000 => "Входящий звонок",
            Some("missed") => "Пропущенный звонок",
            Some("message") if mention && p["mention"] != false => "Вас упомянули",
            Some("message")
                if !mention
                    && p["message"] != false
                    && p["messageScope"] != "mentions"
                    && (p["messageScope"] != "personal"
                        || a["roomKind"] == "dm"
                        || a["roomKind"] == "group") =>
            {
                "Новое сообщение"
            }
            _ => continue,
        };
        let mut url: String = if rid.is_empty() {
            "/?view=requests".into()
        } else {
            format!(
                "/?room={}",
                percent_encoding::utf8_percent_encode(rid, percent_encoding::NON_ALPHANUMERIC)
            )
        };
        if a["kind"] == "call" {
            url.push_str("&view=call");
        }
        out.push(json!({"id":a["id"],"created":a["created"],"room":a["room"],"kind":a["kind"],"title":title,"body":if p["previews"]==true&&!body.is_empty(){body.chars().take(150).collect::<String>()}else{"Открыть Орбиту".into()},"url":url,"silent":p["sounds"]==false}));
    }
    Ok((max, out))
}
fn device(path: PathBuf, h: HeaderMap, ack: Option<Value>, foreground: bool) -> R<Value> {
    if WAKE.get().is_none() {
        return Err(DENY);
    }
    let secret = h
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|s| s.len() == 72)
        .ok_or(DENY)?;
    let mut db = writable(&path)?;
    let tx = sql(db.transaction_with_behavior(if ack.is_some(){rusqlite::TransactionBehavior::Immediate}else{rusqlite::TransactionBehavior::Deferred}))?;
    let d = one(
        &tx,
        &format!("SELECT d.* {LIVE} AND d.token=?2"),
        params![now(), hash(secret)],
    )?
    .ok_or((S::UNAUTHORIZED, "Подписка отозвана"))?;
    let id = d["id"].as_str().ok_or(DB)?;
    if let Some(b) = ack {
        let cursor = b["cursor"].as_i64().ok_or(BAD)?;
        let test = b["test"].as_i64().unwrap_or(0);
        exec(&tx,"UPDATE push_devices SET cursor=max(cursor,min(?,sent)),lastAck=?,lastTestAck=CASE WHEN test=? THEN test ELSE lastTestAck END WHERE id=?",params![cursor,now(),test,id])?;
        sql(tx.commit())?;
        return Ok(json!({}));
    }
    let (cursor, mut list) = items(
        &tx,
        d["user"].as_str().ok_or(DB)?,
        d["cursor"].as_i64().ok_or(DB)?,
    )?;
    if foreground {
        list.retain(|v| v["kind"] == "call" || v["kind"] == "missed")
    }
    let remaining = list.len().saturating_sub(5);
    list.truncate(5);
    Ok(
        json!({"items":list,"remaining":remaining,"cursor":cursor,"test":if d["test"]!=d["lastTestAck"]{d["test"].as_i64().unwrap_or(0).max(0)}else{0}}),
    )
}
pub async fn inbox(
    State(p): State<PathBuf>,
    h: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    task(move || device(p, h, None, q.contains_key("foreground"))).await
}
pub async fn ack(State(p): State<PathBuf>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    if write_allowed(&h).is_err() {
        return reply(DENY.0, json!({"error":DENY.1}));
    }
    task(move || device(p, h, Some(b), false)).await
}
fn flush(db: &Connection, mut deliver: impl FnMut(&str) -> Option<u16>) -> R<()> {
    let targets=sql(rows(db,&format!("SELECT d.id {LIVE} AND (d.test<0 OR EXISTS(SELECT 1 FROM alerts a WHERE a.user=d.user AND a.id>d.sent)) LIMIT 128"),[now()]))?;
    if targets.len() == 128 {
        wake()
    }
    for target in targets {
        let id = target["id"].as_str().ok_or(DB)?;
        let Some(d) = one(
            db,
            &format!("SELECT d.* {LIVE} AND d.id=?2"),
            params![now(), id],
        )?
        else {
            continue;
        };
        let u = d["user"].as_str().ok_or(DB)?;
        let (cursor, list) = items(db, u, d["sent"].as_i64().ok_or(DB)?)?;
        let test = d["test"].as_i64().ok_or(DB)?;
        exec(
            db,
            "UPDATE push_devices SET sent=?,test=abs(test) WHERE id=? AND test=?",
            params![cursor, id, test],
        )?;
        if list.is_empty() && test >= 0 {
            continue;
        }
        for attempt in 0..3 {
            if !exists(
                db,
                &format!("SELECT 1 {LIVE} AND d.id=?2"),
                params![now(), id],
            )? {
                break;
            }
            match deliver(d["endpoint"].as_str().ok_or(DB)?) {
                Some(404 | 410) => {
                    exec(db, "DELETE FROM push_devices WHERE id=?", [id])?;
                    break;
                }
                Some(429 | 500..=599) | None if attempt < 2 => {
                    std::thread::sleep(Duration::from_secs(1 << attempt))
                }
                _ => break,
            }
        }
    }
    Ok(())
}
pub fn start(path: PathBuf) {
    let k = key();
    let delivery = k.is_some() || fcm::config().is_some();
    let (tx, rx) = sync_channel(1);
    if WAKE.set(tx).is_err() {
        return;
    }
    std::thread::spawn(move || {
        let mut android = fcm::Client::default();
        let mut ringing = true;
        loop {
            if ringing {
                let _ = rx.recv_timeout(Duration::from_secs(3));
            } else if rx.recv().is_err() {
                return;
            }

            std::thread::sleep(Duration::from_millis(300));
            if path.with_file_name(".orbita08-hold").exists() {
                std::thread::sleep(Duration::from_secs(1));
                wake();
                continue;
            }
            if writable(&path)
                .and_then(|mut db| {
                    ringing = exists(&db, "SELECT 1 FROM alerts WHERE kind='call' AND seen=0", [])?;
                    if ringing {
                        let tx = sql(
                            db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                        )?;
                        missed(&tx, now())?;
                        sql(tx.commit())?;
                    }
                    if !delivery { return Ok(()); }
                    flush(&db, |endpoint| match endpoint.strip_prefix("fcm:") {
                        Some(token) => android.send(token),
                        None => send(endpoint, k.as_ref()?),
                    })
                })
                .is_err()
            {
                eprintln!("push: database unavailable");
                std::thread::sleep(Duration::from_secs(3));
                wake()
            }
        }
    });
    wake();
}
pub fn joined(db: &Connection, u: &str, r: &str, t: i64) -> R<()> {
    if !exists(db, "SELECT 1 FROM rooms WHERE id=? AND kind='dm'", [r])? {
        return Ok(());
    }
    exec(
        db,
        "UPDATE alerts SET seen=1 WHERE user=? AND room=? AND kind='call' AND seen=0",
        params![u, r],
    )?;
    if exists(
        db,
        "SELECT 1 FROM calls WHERE room=? AND user<>? AND expires>?",
        params![r, u, t],
    )? {
        return Ok(());
    }
    exec(db,"INSERT INTO alerts(user,actor,kind,room,created) SELECT user,?1,'call',?2,?3 FROM room_members WHERE room=?2 AND user<>?1 AND NOT EXISTS(SELECT 1 FROM alerts WHERE room=?2 AND actor=?1 AND kind IN ('call','missed') AND created>?3-60000)",params![u,r,t])?;
    Ok(())
}
pub fn missed(db: &Connection, t: i64) -> R<usize> {
    exec(db,"UPDATE alerts SET kind='expired',seen=1 WHERE kind='call' AND seen=0 AND (created<=?1-30000 OR NOT EXISTS(SELECT 1 FROM calls c WHERE c.user=alerts.actor AND c.room=alerts.room AND c.expires>?1))",[t])?;
    let n=exec(db,"INSERT INTO alerts(user,actor,kind,room,created) SELECT user,actor,'missed',room,? FROM alerts WHERE kind='expired'",[t])?;
    if n > 0 {
        exec(db, "DELETE FROM alerts WHERE kind='expired'", [])?;
    }
    Ok(n)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricted_destinations() {
        assert_eq!(
            audience("https://fcm.googleapis.com/fcm/send/abc").unwrap(),
            "https://fcm.googleapis.com"
        );
        for bad in [
            "https://localhost/a",
            "https://fcm.googleapis.com.evil/a",
            "https://fcm.googleapis.com@evil/a",
            "http://fcm.googleapis.com/a",
            "https://fcm.googleapis.com/a\nurl=x",
        ] {
            assert!(audience(bad).is_err())
        }
    }
    #[test]
    fn push_lifecycle() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test.sqlite");
        crate::storage::migrate(&path).unwrap();
        let db = writable(&path).unwrap();
        let t = now();
        let session = "a".repeat(64);
        db.execute_batch("INSERT INTO users(id,name,login,created,seen) VALUES('a','Alice','alice',1,1),('b','Bob','bob',1,1);
 INSERT INTO rooms(id,kind,name,owner,created) VALUES('chat','dm','DM','a',1);
 INSERT INTO room_members(room,user) VALUES('chat','a'),('chat','b');
 INSERT INTO preferences(user,data) VALUES('a','{\"desktop\":true}')").unwrap();
        db.execute(
            "INSERT INTO sessions(hash,user,expires) VALUES(?,'a',?)",
            params![hash(&session), t + 90000],
        )
        .unwrap();
        let (tx, _rx) = sync_channel(1);
        WAKE.set(tx).unwrap();
        let mut h = HeaderMap::new();
        h.insert(
            "cookie",
            format!("orbita_session={session}").parse().unwrap(),
        );
        let ep = "https://fcm.googleapis.com/fcm/send/mock";
        let device_info =
            manage(&db, "a", &h, "push/subscribe", &json!({"endpoint":ep}), t).unwrap();
        let mut bearer = HeaderMap::new();
        bearer.insert(
            "authorization",
            format!("Bearer {}", device_info["token"].as_str().unwrap())
                .parse()
                .unwrap(),
        );
        let actor = json!({"id":"b","chatBlocked":0});
        let message = json!({"room":"chat","body":"@alice private","id":"one"});
        for _ in 0..2 {
            dispatch(&db, &actor, "messages/send", &message, t).unwrap();
        }
        let mut count = 0;
        for _ in 0..2 {
            flush(&db, |url| {
                assert_eq!(url, ep);
                count += 1;
                Some(201)
            })
            .unwrap();
        }
        assert_eq!(count, 1);
        let get = || device(path.clone(), bearer.clone(), None, false);
        let data = get().unwrap();
        assert_eq!(data["items"][0]["title"], "Вас упомянули");
        assert!(!data.to_string().contains("private"));
        assert_eq!(data["items"][0]["url"], "/?room=chat");
        device(path.clone(), bearer.clone(), Some(data), false).unwrap();
        assert_eq!(get().unwrap()["items"], json!([]));
        joined(&db, "b", "chat", now()).unwrap();
        assert_eq!(get().unwrap()["items"][0]["title"], "Входящий звонок");
        assert_eq!(missed(&db, now()).unwrap(), 1);
        assert_eq!(get().unwrap()["items"][0]["title"], "Пропущенный звонок");
        db.execute(
            "UPDATE preferences SET data='{\"desktop\":true,\"mutedRooms\":[\"chat\"]}'",
            [],
        )
        .unwrap();
        assert_eq!(get().unwrap()["items"], json!([]));
        manage(&db, "a", &h, "push/test", &json!({"endpoint":ep}), t).unwrap();
        flush(&db, |_| Some(410)).unwrap();
        assert!(get().is_err());
        manage(&db, "a", &h, "push/subscribe", &json!({"endpoint":ep}), t).unwrap();
        db.execute("DELETE FROM sessions", []).unwrap();
        assert!(!exists(&db, "SELECT 1 FROM push_devices", []).unwrap());
    }
}
