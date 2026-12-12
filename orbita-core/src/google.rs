mod provider;
use crate::{auth,reply,state_api::{hash,token}};
use axum::{extract::{State,Query,Path},http::{header,HeaderMap,StatusCode as S},response::Response,Json};
use base64::{Engine,engine::general_purpose::URL_SAFE_NO_PAD};
use rusqlite::{Connection,OpenFlags,OptionalExtension,TransactionBehavior,params};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{collections::HashMap,path::PathBuf,time::{Duration,SystemTime,UNIX_EPOCH}};
use url::Url;
use provider::{Google,Provider};

type Error=(S,&'static str);
type R<T>=std::result::Result<T,Error>;
const INVALID:Error=(S::BAD_REQUEST,"Подтверждение Google недействительно или истекло");
const DENIED:Error=(S::FORBIDDEN,"Подтвердите вход в нужный аккаунт");
const CONFLICT:Error=(S::CONFLICT,"Аккаунт уже связан или логин занят");
const BUSY:Error=(S::SERVICE_UNAVAILABLE,"Повторите попытку позже");
const PROVIDER:Error=(S::BAD_GATEWAY,"Не удалось получить подтверждение Google");
const DB:Error=(S::INTERNAL_SERVER_ERROR,"Ошибка базы данных");
const LIFE:i64=300000;
static SLOTS:tokio::sync::Semaphore=tokio::sync::Semaphore::const_new(8);
struct Config{client:String,secret:String,redirect:String}
fn config()->R<Config>{
 let read=|k|std::env::var(k).map_err(|_|BUSY);
 let client=read("ORBITA_GOOGLE_CLIENT_ID")?;let secret=read("ORBITA_GOOGLE_CLIENT_SECRET")?;let redirect=read("ORBITA_GOOGLE_REDIRECT_URI")?;
 let url=Url::parse(&redirect).map_err(|_|BUSY)?;
 if !client.ends_with(".apps.googleusercontent.com")||!client.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'.'|b'-'|b'_'))||secret.trim().is_empty()||secret.trim()!=secret||url.scheme()!="https"||url.path()!="/api/auth/google/callback"||url.username()!=""||url.password().is_some()||url.query().is_some()||url.fragment().is_some()||url.origin().ascii_serialization()!=read("ORBITA_TEST_ORIGIN")?{return Err(BUSY)}
 Ok(Config{client,secret,redirect})
}
pub(crate) fn status()->&'static str{
 if config().is_ok()&&std::env::var("ORBITA_ALLOW_TEST_WRITES").as_deref()==Ok("YES"){"Настроен"}else if ["ORBITA_GOOGLE_CLIENT_ID","ORBITA_GOOGLE_CLIENT_SECRET","ORBITA_GOOGLE_REDIRECT_URI"].iter().all(|k|std::env::var(k).unwrap_or_default().is_empty()){"Не настроен"}else{"Ошибка конфигурации"}
}
fn now()->i64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64}
#[track_caller]
fn sql<T>(v:rusqlite::Result<T>)->R<T>{v.map_err(crate::storage::failure)}
fn database(path:&PathBuf)->R<Connection>{
 if std::env::var("ORBITA_ALLOW_TEST_WRITES").as_deref()!=Ok("YES"){return Err(DENIED)}
 let db=sql(Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_WRITE))?;
 sql(db.busy_timeout(Duration::from_secs(5)))?;sql(db.execute_batch("PRAGMA foreign_keys=ON"))?;Ok(db)
}
fn origin(h:&HeaderMap)->R<()>{
 let expected=std::env::var("ORBITA_TEST_ORIGIN").map_err(|_|DENIED)?;
 if h.get(header::ORIGIN).and_then(|v|v.to_str().ok())!=Some(expected.as_str()){return Err(DENIED)}Ok(())
}
fn actor(db:&Connection,s:&str)->R<(String,Option<String>)>{
 sql(db.query_row("SELECT u.id,u.password FROM users u JOIN sessions s ON s.user=u.id WHERE s.hash=? AND s.expires>? AND u.banned=0",params![s,now()],|r|Ok((r.get(0)?,r.get(1)?))).optional())?.ok_or(DENIED)
}
fn confirm(stored:Option<&str>,body:&Value)->R<()>{
 let raw=body["password"].as_str().filter(|s|!s.is_empty()&&s.len()<=512).ok_or(DENIED)?;
 let pwd=stored.ok_or(DENIED)?;let (salt,_)=pwd.split_once(':').ok_or(DENIED)?;
 if !auth::equal(&auth::password(raw,salt),pwd){return Err(DENIED)}Ok(())
}
fn challenge_cookie(value:&str,age:u32)->String{format!("__Host-orbita_oidc={value}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={age}")}
fn browser(h:&HeaderMap)->R<String>{
 h.get(header::COOKIE).and_then(|v|v.to_str().ok()).and_then(|v|v.split(';').map(str::trim).find_map(|s|s.strip_prefix("__Host-orbita_oidc="))).filter(|s|s.len()==64&&s.bytes().all(|c|c.is_ascii_hexdigit())).map(hash).ok_or(INVALID)
}
fn redirect(loc:&str)->Response{
 let mut r=reply(S::SEE_OTHER,json!({}));r.headers_mut().insert(header::LOCATION,loc.parse().expect("encoded location"));r.headers_mut().insert(header::REFERRER_POLICY,"no-referrer".parse().unwrap());r
}
fn add_cookie(r:&mut Response,value:&str){r.headers_mut().append(header::SET_COOKIE,value.parse().expect("server cookie"));}
fn begin(path:PathBuf,h:HeaderMap,body:Option<Value>)->R<Response>{
 let cfg=config()?;let mut db=database(&path)?;let t=now();
 let tx=sql(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
 let session=if let Some(b)=body.as_ref(){origin(&h)?;let s=hash(&token(&h));let (id,p)=actor(&tx,&s)?;
  if !sql(auth::rate(&tx,&format!("google-proof:{id}"),8,t))?{sql(tx.commit())?;return Err(BUSY)}
  if let Err(e)=confirm(p.as_deref(),b){sql(tx.commit())?;return Err(e)}Some(s)
 }else{
  let active=token(&h);
  if !active.is_empty()&&sql(tx.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE hash=? AND expires>?)",params![hash(&active),t],|r|r.get::<_,bool>(0)))?{return Err((S::CONFLICT,"Для привязки Google откройте настройки аккаунта"))}None
 };
 sql(tx.execute("DELETE FROM google_requests WHERE expires<=?",[t]))?;
 let count:i64=sql(tx.query_row("SELECT count(*) FROM google_requests",[],|r|r.get(0)))?;if count>=512{return Err(BUSY)}
 let state=auth::random();let nonce=auth::random();let verifier=auth::random();let binding=auth::random();
 sql(tx.execute("INSERT INTO google_requests VALUES(?,?,?,?,?,?)",params![hash(&state),hash(&binding),nonce,verifier,session,t+LIFE]))?;sql(tx.commit())?;
 let mut url=Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
 url.query_pairs_mut().extend_pairs([("client_id",cfg.client.as_str()),("redirect_uri",&cfg.redirect),("scope","openid email profile"),("response_type","code"),("state",&state),("nonce",&nonce),("code_challenge",&URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))),("code_challenge_method","S256"),("prompt","select_account")]);
 let mut r=if body.is_some(){reply(S::OK,json!({"url":url.as_str()}))}else{redirect(url.as_str())};add_cookie(&mut r,&challenge_cookie(&binding,300));Ok(r)
}
struct Pending{nonce:String,verifier:String,session:Option<String>}
fn consume(db:&mut Connection,state:&str,browser:&str,code:Option<&str>)->R<Pending>{
 if state.len()!=64{return Err(INVALID)}
 let tx=sql(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
 let pending=sql(tx.query_row("DELETE FROM google_requests WHERE state=? AND browser=? AND expires>? RETURNING nonce,verifier,session",params![hash(state),browser,now()],|r|Ok(Pending{nonce:r.get(0)?,verifier:r.get(1)?,session:r.get(2)?})).optional())?.ok_or(INVALID)?;
 if let Some(c)=code{if c.is_empty()||c.len()>4096{return Err(INVALID)}
 let n=sql(tx.execute("INSERT OR IGNORE INTO google_used_codes VALUES(?,?)",params![hash(c),now()+900000]))?;
 if n!=1{sql(tx.commit())?;return Err(INVALID)}}
 sql(tx.commit())?;Ok(pending)
}
fn finish(db:&mut Connection,c:&Value,p:&Pending,h:&HeaderMap)->R<Response>{
 let sub=c["sub"].as_str().ok_or(INVALID)?;let t=now();
 let tx=sql(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
 let linked:Option<String>=sql(tx.query_row("SELECT user FROM external_accounts WHERE provider='google' AND subject=?",[sub],|r|r.get(0)).optional())?;
 let picture=c["picture"].as_str().filter(|s|s.len()<2048&&Url::parse(s).is_ok_and(|u|u.scheme()=="https"&&u.host_str()==Some("lh3.googleusercontent.com")&&u.username().is_empty()&&u.password().is_none()));
 let mut r=redirect("/");
 if let Some(s)=&p.session{
  if !auth::equal(s,&hash(&token(h))){return Err(DENIED)}
  let (id,_)=actor(&tx,s)?;
  if linked.as_ref().is_some_and(|u|u!=&id){return Err(CONFLICT)}
  if linked.is_none(){
   if sql(tx.execute("INSERT OR IGNORE INTO external_accounts(provider,subject,user,picture) VALUES('google',?,?,?)",params![sub,id,picture]))?!=1{return Err(CONFLICT)}
   sql(tx.execute("UPDATE users SET google=? WHERE id=?",params![sub,id]))?;
   sql(tx.execute("INSERT INTO audit(actor,action,target,created) VALUES(?,'google_link',?,?)",params![id,id,t]))?;
  }
 }else{
  let id=if let Some(id)=linked{let banned:bool=sql(tx.query_row("SELECT banned FROM users WHERE id=?",[&id],|r|r.get(0)))?;if banned{return Err(DENIED)}id}else{
   let id=uuid::Uuid::new_v4().to_string();let login=format!("g_{}",&auth::random()[..20]);
   let name:String=c["name"].as_str().unwrap_or("").trim().chars().filter(|c|!c.is_control()).take(32).collect();
   let name=if name.is_empty(){"Участник"}else{&name};
   sql(tx.execute("INSERT INTO users(id,login,name,google,created,seen) VALUES(?,?,?,?,?,?)",params![id,login,name,sub,t,t]))?;
   sql(tx.execute("INSERT INTO external_accounts VALUES('google',?,?,?,1)",params![sub,id,picture]))?;id
  };
  let cookie=sql(auth::session(&tx,&id,t))?;
  let raw=cookie.strip_prefix("orbita_session=").and_then(|c|c.split(';').next()).ok_or(DB)?;
  sql(tx.execute("INSERT INTO google_proofs VALUES(?,?)",params![hash(raw),t+LIFE]))?;add_cookie(&mut r,&cookie);
 }
 sql(tx.commit())?;Ok(r)
}
fn callback_db(db:&mut Connection,h:&HeaderMap,q:&HashMap<String,String>,cfg:Config,provider:&impl Provider)->R<Response>{
 let code=q.get("code").map(String::as_str);
 let p=consume(db,q.get("state").ok_or(INVALID)?,&browser(h)?,code)?;
 if q.contains_key("error"){return Ok(return_error((S::BAD_REQUEST,"Вход через Google отменён")))}
 if let Some(s)=p.session.as_ref(){if !auth::equal(s,&hash(&token(h))){return Err(DENIED)}actor(db,s)?;}
 let form=url::form_urlencoded::Serializer::new(String::new()).extend_pairs([("code",code.ok_or(INVALID)?),("client_id",cfg.client.as_str()),("client_secret",&cfg.secret),("redirect_uri",&cfg.redirect),("grant_type","authorization_code"),("code_verifier",&p.verifier)]).finish();
 let token=provider.exchange(&form)?;let claims=provider::verified(provider,&token,&cfg.client,&p.nonce)?;
 finish(db,&claims,&p,h)
}
fn account(db:&mut Connection,h:&HeaderMap,action:&str,b:&Value)->R<Response>{
 let t=now();let tx=sql(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
 let s=hash(&token(h));let (id,pwd)=actor(&tx,&s)?;
 match action{
 "unlink"=>{
  if !sql(auth::rate(&tx,&format!("google-proof:{id}"),8,t))?{sql(tx.commit())?;return Err(BUSY)}
  if let Err(e)=confirm(pwd.as_deref(),b){sql(tx.commit())?;return Err(e)}
  sql(tx.execute("DELETE FROM external_accounts WHERE provider='google' AND user=?",[&id]))?;sql(tx.execute("UPDATE users SET google=NULL WHERE id=?",[&id]))?;
  sql(tx.execute("DELETE FROM google_requests WHERE session IN(SELECT hash FROM sessions WHERE user=?)",[&id]))?;
  sql(tx.execute("DELETE FROM sessions WHERE user=? AND hash<>?",params![id,s]))?;
  sql(tx.execute("INSERT INTO audit(actor,action,target,created) VALUES(?,'google_unlink',?,?)",params![id,id,t]))?;
 },
 "password"=>{
  if pwd.is_some()||sql(tx.execute("DELETE FROM google_proofs WHERE session=? AND expires>?",params![s,t]))?!=1{return Err(DENIED)}
  let raw=b["password"].as_str().filter(|v|(12..=128).contains(&v.encode_utf16().count())).ok_or((S::BAD_REQUEST,"Пароль должен содержать от 12 до 128 символов"))?;
  sql(tx.execute("UPDATE users SET password=? WHERE id=? AND password IS NULL",params![auth::password(raw,&auth::random()),id]))?;
  sql(tx.execute("DELETE FROM sessions WHERE user=? AND hash<>?",params![id,s]))?;
 },
 "login"=>{
  crate::storage::terms(&b)?;
  let login=b["login"].as_str().unwrap_or("").trim().to_ascii_lowercase();
  if login=="graph"||!(3..=24).contains(&login.len())||!login.bytes().all(|v|v.is_ascii_lowercase()||v.is_ascii_digit()||v==b'_'){return Err((S::BAD_REQUEST,"Выберите свободный логин из 3–24 латинских букв, цифр или подчёркиваний"))}
  if sql(tx.execute("UPDATE external_accounts SET needs_login=0 WHERE user=? AND needs_login=1",[&id]))?!=1{return Err(DENIED)}
  if sql(tx.execute("UPDATE OR IGNORE users SET login=? WHERE id=?",params![login,id]))?!=1{return Err(CONFLICT)}
  sql(crate::storage::consent(&tx,&id,t))?;
 },_=>return Err(INVALID)
 }
 sql(tx.commit())?;Ok(reply(S::OK,json!({"ok":true})))
}
async fn work(f:impl FnOnce()->R<Response>+Send+'static)->R<Response>{
 let permit=SLOTS.try_acquire().map_err(|_|BUSY)?;
 tokio::task::spawn_blocking(move||{let _p=permit;f()}).await.map_err(|_|BUSY)?
}
fn return_error(e:Error)->Response{
 let qs=url::form_urlencoded::Serializer::new(String::new()).append_pair("authError",e.1).finish();redirect(&format!("/?{qs}"))
}
pub async fn start(State(p):State<PathBuf>,h:HeaderMap)->Response{work(move||begin(p,h,None)).await.unwrap_or_else(return_error)}
pub async fn callback(State(p):State<PathBuf>,h:HeaderMap,Query(q):Query<HashMap<String,String>>)->Response{
 match work(move||callback_db(&mut database(&p)?,&h,&q,config()?,&Google)).await{
  Ok(mut r)=>{add_cookie(&mut r,&challenge_cookie("",0));r},Err(e)=>return_error(e)
 }
}
fn cancel(db:&Connection,h:&HeaderMap)->R<Response>{
 if let Ok(binding)=browser(h){sql(db.execute("DELETE FROM google_requests WHERE browser=?",[binding]))?;}
 let mut r=reply(S::OK,json!({"ok":true}));add_cookie(&mut r,&challenge_cookie("",0));Ok(r)
}
pub async fn action(State(p):State<PathBuf>,Path(a):Path<String>,h:HeaderMap,Json(b):Json<Value>)->Response{
 work(move||{origin(&h)?;if a=="link"{begin(p,h,Some(b))}else if a=="cancel"{cancel(&database(&p)?,&h)}else{account(&mut database(&p)?,&h,&a,&b)}}).await.unwrap_or_else(|e|reply(e.0,json!({"error":e.1})))
}

#[cfg(test)]
mod tests{
 use super::*;
 use std::{fs,process::{Command,Stdio},io::Write};
 struct MockGoogle{dir:tempfile::TempDir,claims:Value}
 impl MockGoogle{
  fn new(nonce:&str)->Self{let dir=tempfile::tempdir().unwrap();
   assert!(Command::new("openssl").current_dir(dir.path()).args(["req","-x509","-newkey","rsa:2048","-nodes","-subj","/CN=mock","-keyout","key","-out","cert","-days","1"]).stderr(Stdio::null()).status().unwrap().success());
   Self{dir,claims:json!({"iss":"https://accounts.google.com","sub":"subject-01","aud":"client","nonce":nonce,"exp":now()/1000+300,"iat":now()/1000,"email_verified":true,"name":"Graph"})}}
  fn sign(&self)->String{
   let h=URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","kid":"mock"}"#);let p=URL_SAFE_NO_PAD.encode(self.claims.to_string());let input=format!("{h}.{p}");
   let mut child=Command::new("openssl").current_dir(self.dir.path()).args(["dgst","-sha256","-sign","key"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
   child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();let out=child.wait_with_output().unwrap();assert!(out.status.success());
   format!("{input}.{}",URL_SAFE_NO_PAD.encode(out.stdout))
  }
 }
 impl Provider for MockGoogle{
  fn exchange(&self,form:&str)->R<String>{assert!(form.contains("code_verifier="));Ok(self.sign())}
  fn certificate(&self,kid:&str)->R<String>{assert_eq!(kid,"mock");Ok(fs::read_to_string(self.dir.path().join("cert")).unwrap())}
 }
 fn tempdb()->(tempfile::TempDir,Connection){let dir=tempfile::tempdir().unwrap();let path=dir.path().join("test.sqlite");crate::storage::migrate(&path).unwrap();let db=Connection::open(path).unwrap();db.execute_batch("PRAGMA foreign_keys=ON").unwrap();(dir,db)}
 #[test]fn signature_and_claims(){
  let mut provider=MockGoogle::new("chosen");let token=provider.sign();assert!(provider::verified(&provider,&token,"client","chosen").is_ok());
  let mut bad=token.split('.').map(str::to_owned).collect::<Vec<_>>();bad[2]=URL_SAFE_NO_PAD.encode([0u8;256]);assert!(provider::verified(&provider,&bad.join("."),"client","chosen").is_err());
  for(k,v)in [("iss",json!("other")),("aud",json!("other")),("nonce",json!("other")),("exp",json!(0)),("azp",json!("other")),("email_verified",json!(false))]{let old=provider.claims[k].clone();provider.claims[k]=v;assert!(provider::verified(&provider,&provider.sign(),"client","chosen").is_err());provider.claims[k]=old;}
 }
 #[test]fn browser_bound_single_use(){
  let(_dir,mut db)=tempdb();let s="a".repeat(64);
  let seed=|db:&Connection,t:i64|{db.execute("INSERT INTO google_requests VALUES(?,'browser','nonce','verify',NULL,?)",params![hash(&s),t]).unwrap();};
  seed(&db,now()-1);assert!(consume(&mut db,&s,"browser",Some("code")).is_err());
  db.execute("DELETE FROM google_requests",[]).unwrap();seed(&db,now()+LIFE);
  assert!(consume(&mut db,&"z".repeat(64),"browser",Some("code")).is_err());assert!(consume(&mut db,&s,"other",Some("code")).is_err());
  assert!(consume(&mut db,&s,"browser",Some("code")).is_ok());assert!(consume(&mut db,&s,"browser",Some("code")).is_err());seed(&db,now()+LIFE);assert!(consume(&mut db,&s,"browser",Some("code")).is_err());
 }
 #[test]fn cancel_is_browser_scoped(){
  let(_dir,mut db)=tempdb();let s="a".repeat(64);let other="b".repeat(64);let binding=auth::random();let other_binding=auth::random();
  for (state,key) in [(&s,&binding),(&other,&other_binding)]{db.execute("INSERT INTO google_requests VALUES(?,?,?,?,NULL,?)",params![hash(state),hash(key),"nonce","verifier",now()+LIFE]).unwrap();}
  let mut h=HeaderMap::new();h.insert(header::COOKIE,format!("__Host-orbita_oidc={binding}").parse().unwrap());
  let r=cancel(&db,&h).unwrap();assert_eq!(r.status(),S::OK);assert!(r.headers()[header::SET_COOKIE].to_str().unwrap().contains("Max-Age=0"));
  assert!(consume(&mut db,&s,&hash(&binding),Some("cancelled-code")).is_err());
  assert!(consume(&mut db,&other,&hash(&other_binding),Some("other-code")).is_ok());
 }
 #[test]fn callback_creates_session(){
  let(_dir,mut db)=tempdb();let s=auth::random();let binding=auth::random();
  db.execute("INSERT INTO google_requests VALUES(?,?,?,?,NULL,?)",params![hash(&s),hash(&binding),"chosen","verifier",now()+LIFE]).unwrap();
  let provider=MockGoogle::new("chosen");let mut h=HeaderMap::new();h.insert(header::COOKIE,format!("__Host-orbita_oidc={binding}").parse().unwrap());
  let q=HashMap::from([("state".into(),s),("code".into(),"code".into())]);let cfg=Config{client:"client".into(),secret:"fixture".into(),redirect:"https://test.invalid/api/auth/google/callback".into()};
  let r=callback_db(&mut db,&h,&q,cfg,&provider).unwrap();assert_eq!(r.status(),S::SEE_OTHER);assert!(r.headers()[header::SET_COOKIE].to_str().unwrap().starts_with("orbita_session="));
 }
 #[test]fn blocked_identity_and_link_ownership(){
  let(_dir,mut db)=tempdb();let mut h=HeaderMap::new();let mut p=Pending{nonce:String::new(),verifier:String::new(),session:None};
  db.execute("INSERT INTO users(id,name,login,admin,created,seen) VALUES('original','Graph','graph',1,1,1)",[]).unwrap();
  let c=json!({"name":"Graph","sub":"other-identity"});assert!(finish(&mut db,&c,&p,&h).is_ok());
  let uid:String=db.query_row("SELECT user FROM external_accounts WHERE subject='other-identity'",[],|r|r.get(0)).unwrap();assert_ne!(uid,"original");
  assert_eq!(0,db.query_row("SELECT admin FROM users WHERE id=?",[&uid],|r|r.get::<_,i64>(0)).unwrap());
  db.execute("UPDATE users SET banned=1 WHERE id=?",[&uid]).unwrap();assert!(finish(&mut db,&c,&p,&h).is_err());
  let raw=auth::random();p.session=Some(hash(&raw));db.execute("INSERT INTO sessions VALUES(?,'original',?)",params![hash(&raw),now()+LIFE]).unwrap();
  let other=json!({"sub":"second"});assert!(finish(&mut db,&other,&p,&h).is_err());h.insert(header::COOKIE,format!("orbita_session={raw}").parse().unwrap());
  assert!(finish(&mut db,&c,&p,&h).is_err());assert!(finish(&mut db,&other,&p,&h).is_ok());
  let b=json!({"password":"example-long-password"});assert!(account(&mut db,&h,"unlink",&b).is_err());
  db.execute("INSERT INTO google_proofs VALUES(?,?)",params![hash(&raw),now()+LIFE]).unwrap();assert!(account(&mut db,&h,"password",&b).is_ok());assert!(account(&mut db,&h,"unlink",&b).is_ok());
 }
}
