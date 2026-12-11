use base64::{Engine,engine::general_purpose::STANDARD};
use hmac::{Hmac,Mac};
use sha1::Sha1;
use serde_json::{json,Value};

pub fn ice(user:&str,now_ms:i64)->(Vec<Value>,bool){
 let mut servers=vec![json!({"urls":"stun:stun.l.google.com:19302"})];
 let urls:Vec<String>=std::env::var("ORBITA_TURN_URLS").unwrap_or_default().split(',').map(str::trim)
  .filter(|u|u.starts_with("turn:")||u.starts_with("turns:")).map(str::to_owned).collect();
 if let Ok(secret)=std::env::var("ORBITA_TURN_SECRET"){
  if secret.len()>=32 && !urls.is_empty(){
   let username=format!("{}:{}",now_ms/1000+3600,user);
   let mut mac=Hmac::<Sha1>::new_from_slice(secret.as_bytes()).expect("HMAC supports variable length keys");
   mac.update(username.as_bytes());
   servers.push(json!({"urls":urls,"username":username,"credential":STANDARD.encode(mac.finalize().into_bytes())}));
   return (servers,true)
  }
 }
 (servers,false)
}
