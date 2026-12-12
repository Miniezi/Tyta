mod google;
mod chat;
mod auth;
mod state_api;
use axum::{extract::State, http::{header, StatusCode}, response::{IntoResponse, Response}, routing::get, Json, Router};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, time::Duration};

mod runtime;
mod storage;
mod transport;
fn android_origin(db:&Connection)->rusqlite::Result<Option<String>> {
 db.query_row("SELECT android_origin FROM service_config WHERE slot=1",[],|r|r.get(0))
}
fn open_readonly(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_secs(5))?;
    if std::env::var("ORBITA_ALLOW_TEST_WRITES").as_deref()==Ok("YES"){return Ok(db)}
    // Old read-only preview snapshots cannot receive migrations. Provide empty
    // activity relations on this connection until the writable server upgrades it.
    let migrated:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='view' AND name='presence_policy')",[],|r|r.get(0))?;
    if !migrated {
        db.execute_batch("CREATE TEMP VIEW presence_policy AS SELECT id,'{}' AS policy FROM users;
            CREATE TEMP TABLE room_activity(room TEXT,user TEXT,visited INTEGER,entered INTEGER,typing INTEGER,lastRead INTEGER,published INTEGER);")?;
    }
    if !db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='service_config')",[],|r|r.get::<_,bool>(0))?{db.execute_batch("CREATE TEMP TABLE service_config(slot INTEGER,owner TEXT,android_origin TEXT); INSERT INTO service_config VALUES(1,NULL,NULL)")?;}
    if !db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='external_accounts')",[],|r|r.get::<_,bool>(0))?{db.execute_batch("CREATE TEMP TABLE external_accounts(user TEXT,needs_login INTEGER,picture TEXT)")?;}
    Ok(db)
}
fn reply(status: StatusCode, body: Value) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")], Json(body)).into_response()
}
async fn ready(State(path):State<PathBuf>)->Response{
 match tokio::task::spawn_blocking(move||{let db=open_readonly(&path)?;db.query_row("SELECT 1 FROM service_config WHERE slot=1",[],|r|r.get::<_,i64>(0))}).await{
  Ok(Ok(1))=>reply(StatusCode::OK,json!({"ready":true})),
  _=>reply(StatusCode::SERVICE_UNAVAILABLE,json!({"ready":false}))
 }
}
async fn health() -> Response {
    reply(StatusCode::OK, json!({"service":"orbita-core","version":env!("CARGO_PKG_VERSION"),"status":"ok"}))
}
async fn origin(State(path): State<PathBuf>) -> Response {
    match tokio::task::spawn_blocking(move || android_origin(&open_readonly(&path)?)).await {
        Ok(Ok(value)) => reply(StatusCode::OK, json!({"service":"orbita","origin":value})),
        _ => reply(StatusCode::SERVICE_UNAVAILABLE, json!({"error":"Р‘Р°Р·Р° РЅРµРґРѕСЃС‚СѓРїРЅР°"})),
    }
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(std::env::var("ORBITA_DB")?);
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice(){
        [cmd] if cmd=="migrate"=>{storage::migrate(&path)?;return Ok(())},
        [cmd,login] if cmd=="bootstrap-owner"=>{storage::migrate(&path)?;storage::appoint(&path,login)?;return Ok(())},
        [cmd,old,new] if cmd=="transfer-owner"=>{storage::set_owner(&path,Some(old.as_str()),new)?;return Ok(())},
        []=>{},_=>return Err("РћР¶РёРґР°Р»РѕСЃСЊ migrate РёР»Рё bootstrap-owner LOGIN".into())
    }
    if std::env::var("ORBITA_ALLOW_TEST_WRITES").as_deref()==Ok("YES"){storage::migrate(&path)?;}
    android_origin(&open_readonly(&path)?)?;
    if std::env::var("ORBITA_ALLOW_TEST_WRITES").as_deref()==Ok("YES"){chat::push::start(path.clone());tokio::spawn(runtime::maintain(path.clone()));}
    let web_root = PathBuf::from(std::env::var("ORBITA_WEB_ROOT").unwrap_or_else(|_| "web/dist".into()));
    let hold_file=path.with_file_name(".orbita08-hold");
    let held=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(hold_file.exists()));
    let app = Router::new()
.route("/api/push/config",get(chat::push::config))
.route("/api/push/inbox",get(chat::push::inbox))
.route("/api/push/ack",axum::routing::post(chat::push::ack)).route("/api/admin/{kind}/{action}",axum::routing::post(chat::admin::destructive)).route("/api/file",get(chat::files::download)).route("/api/upload",axum::routing::post(chat::files::upload)).route("/api/profile",axum::routing::post(chat::profile)).route("/api/admin/{action}",get(chat::admin::get).post(chat::admin::post)).route("/api/events",get(chat::events::upgrade)).route("/ready",get(ready)).route("/health", get(health)).route("/api/android/origin", get(origin)).route("/api/state", get(state_api::state)).route("/api/auth/google",get(google::start)).route("/api/auth/google/start",get(google::start)).route("/api/auth/google/callback",get(google::callback)).route("/api/auth/google/{action}",axum::routing::post(google::action)).route("/api/auth/config", get(auth::config)).route("/api/auth/{action}", axum::routing::post(auth::handle)).route("/api/room", get(chat::read_room)).route("/api/users", get(chat::search_users)).route("/api/voice/poll", get(chat::poll)).route("/api/{group}/{action}", axum::routing::post(chat::write)).route("/api/preferences", get(chat::extras::get_preferences).post(chat::extras::post_preferences)).route("/api/alerts", get(chat::extras::get_alerts).post(chat::extras::post_alerts)).route("/api/messages/search", get(chat::extras::get_search)).route("/api/messages/pins", get(chat::extras::get_pins)).route("/api/block", axum::routing::post(chat::block)).layer(axum::extract::DefaultBodyLimit::max(64000)).with_state(path)
        .fallback_service(tower_http::services::ServeDir::new(web_root))
        .layer(axum::middleware::from_fn(move |request:axum::extract::Request,next:axum::middleware::Next|{
            let flag=held.clone();let file=hold_file.clone();
            async move{
                use std::sync::atomic::Ordering;
                if flag.load(Ordering::Acquire) && request.uri().path().starts_with("/api/"){
                    match tokio::fs::try_exists(file).await{
                        Ok(false)=>flag.store(false,Ordering::Release),
                        _=>return reply(StatusCode::SERVICE_UNAVAILABLE,json!({"error":"Проверка обновления"}))
                    }
                }
                let path=request.uri().path();
                let revalidate=matches!(path,"/"|"/index.html"|"/version.json"|"/notification-worker.js"|"/manifest.webmanifest");
                let mut response=next.run(request).await;
                if revalidate{response.headers_mut().insert(header::CACHE_CONTROL,axum::http::HeaderValue::from_static("no-store"));}
                response
            }
        }));
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,std::env::var("ORBITA_LOCAL_PORT").ok().and_then(|v|v.parse::<u16>().ok()).unwrap_or(8793))).await?;
    eprintln!(r#"{{"event":"listening","port":8793}}"#);
    axum::serve(listener, app).with_graceful_shutdown(runtime::shutdown()).await?;
    Ok(())
}

