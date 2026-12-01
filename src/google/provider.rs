use super::*;
use std::ffi::CString;
use std::sync::{Mutex,LazyLock};
unsafe extern "C"{
 fn orbita_https(token:i32,form:*const std::ffi::c_char,out:*mut u8,cap:usize,written:*mut usize)->i32;
 fn orbita_verify(cert:*const u8,len:i32,msg:*const u8,size:usize,sig:*const u8,siglen:usize)->i32;
}
static CLIENT:Mutex<()>=Mutex::new(());
static KEYS:LazyLock<Mutex<(i64,Value)>>=LazyLock::new(||Mutex::new((0,Value::Null)));
fn request(form:Option<&str>)->R<Value>{
 let input=CString::new(form.unwrap_or("")).map_err(|_|INVALID)?;
 let mut out=vec![0;65536];let mut len=0;
 let _client=CLIENT.lock().map_err(|_|BUSY)?;
 let ok=unsafe{orbita_https(i32::from(form.is_some()),input.as_ptr(),out.as_mut_ptr(),out.len(),&mut len)};
 if ok!=1{return Err(PROVIDER)}
 serde_json::from_slice(out.get(..len).ok_or(PROVIDER)?).map_err(|_|PROVIDER)
}
pub(super) trait Provider{fn exchange(&self,form:&str)->R<String>;fn certificate(&self,kid:&str)->R<String>;}
pub(super) struct Google;
impl Provider for Google{
 fn exchange(&self,form:&str)->R<String>{request(Some(form))?["id_token"].as_str().filter(|s|s.len()<=16384).map(str::to_owned).ok_or(PROVIDER)}
 fn certificate(&self,kid:&str)->R<String>{
  let mut cache=KEYS.lock().map_err(|_|BUSY)?;let t=now();
  if t-cache.0>=600000||(cache.1.get(kid).is_none()&&t-cache.0>=30000){
   let keys=request(None)?;if !keys.is_object(){return Err(PROVIDER)}*cache=(t,keys);
  }
  cache.1[kid].as_str().map(str::to_owned).ok_or(INVALID)
 }
}
pub(super) fn verified(provider:&impl Provider,token:&str,client:&str,nonce:&str)->R<Value>{
 if token.len()>16384{return Err(INVALID)}
 let mut parts=token.split('.');let h=parts.next().ok_or(INVALID)?;let p=parts.next().ok_or(INVALID)?;let sig=parts.next().ok_or(INVALID)?;
 if parts.next().is_some(){return Err(INVALID)}
 let parse=|s:&str|->R<Value>{serde_json::from_slice(&URL_SAFE_NO_PAD.decode(s).map_err(|_|INVALID)?).map_err(|_|INVALID)};
 let header=parse(h)?;if header["alg"]!="RS256"||header.get("crit").is_some(){return Err(INVALID)}
 let pem=provider.certificate(header["kid"].as_str().filter(|s|!s.is_empty()&&s.len()<=128).ok_or(INVALID)?)?;
 let signature=URL_SAFE_NO_PAD.decode(sig).map_err(|_|INVALID)?;let msg=format!("{h}.{p}");
 if unsafe{orbita_verify(pem.as_ptr(),pem.len() as i32,msg.as_ptr(),msg.len(),signature.as_ptr(),signature.len())}!=1{return Err(INVALID)}
 let c=parse(p)?;let t=now()/1000;let aud=&c["aud"];
 let audience=aud.as_str()==Some(client)||aud.as_array().is_some_and(|a|a.iter().any(|v|v==client)&&(a.len()==1||c["azp"]==client));
 if !audience||(c.get("azp").is_some()&&c["azp"]!=client)||!matches!(c["iss"].as_str(),Some("https://accounts.google.com"|"accounts.google.com"))||
 c["exp"].as_i64().unwrap_or(0)<=t||c["iat"].as_i64().is_none_or(|v|v<0||v>t+60)||c.get("nbf").is_some_and(|v|v.as_i64().is_none_or(|n|n>t+60))||
 !auth::equal(c["nonce"].as_str().unwrap_or(""),nonce)||c["sub"].as_str().is_none_or(|s|s.is_empty()||s.len()>255||!s.bytes().all(|v|v.is_ascii_graphic()))||c["email_verified"]!=true{return Err(INVALID)}
 Ok(c)
}
