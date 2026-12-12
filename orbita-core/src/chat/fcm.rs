// The server key is never part of the public Firebase client configuration.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B, Engine};
use openssl::{hash::MessageDigest, pkey::PKey, sign::Signer};
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::OnceLock,
};
static CONFIG: OnceLock<Value> = OnceLock::new();
pub fn config() -> Option<&'static Value> {
    CONFIG
        .get_or_init(|| load().unwrap_or(Value::Null))
        .as_object()?;
    CONFIG.get()
}
fn load() -> Option<Value> {
    let cfg: Value =
        serde_json::from_slice(&std::fs::read(std::env::var("ORBITA_FIREBASE_CLIENT").ok()?).ok()?)
            .ok()?;
    let account: Value =
        serde_json::from_slice(&std::fs::read(std::env::var("ORBITA_FCM_ACCOUNT").ok()?).ok()?)
            .ok()?;
    PKey::private_key_from_pem(account["private_key"].as_str()?.as_bytes()).ok()?;
    if account["type"] != "service_account" || account["client_email"].as_str()?.is_empty() {
        return None;
    }
    public(&cfg, account["project_id"].as_str()?)
}
fn public(cfg: &Value, project: &str) -> Option<Value> {
    let info = &cfg["project_info"];
    if info["project_id"] != project
        || project.is_empty()
        || !project
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return None;
    }
    let client = cfg["client"].as_array()?.iter().find(|x| {
        x["client_info"]["android_client_info"]["package_name"] == "site.orbita.client"
    })?;
    Some(
        json!({"projectId":project,"senderId":info["project_number"].as_str()?,"appId":client["client_info"]["mobilesdk_app_id"].as_str()?,"apiKey":client["api_key"][0]["current_key"].as_str()?}),
    )
}
pub fn token(s: &str) -> bool {
    (40..=2044).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b':'))
}
// Send credentials via stdin only. Endpoints are fixed; redirects are disabled.
fn post(url: &str, data: &str, access: Option<&str>) -> Option<(u16, Value)> {
    let header = if let Some(token) = access {
        if !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-~/+=".contains(&b))
        {
            return None;
        }
        format!("header = \"Authorization: Bearer {token}\"\nheader = \"Content-Type: application/json\"\n")
    } else {
        String::new()
    };
    let cfg = format!("{header}data-raw = {}\n", json!(data));
    let mut child = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-s",
            "--proto",
            "=https",
            "--max-time",
            "8",
            "--max-filesize",
            "65536",
            "-w",
            "\n%{http_code}",
            "--config",
            "-",
            url,
        ])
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
    let (body, status) = std::str::from_utf8(&out.stdout).ok()?.rsplit_once('\n')?;
    Some((status.parse().ok()?, serde_json::from_str(body).ok()?))
}
fn oauth() -> Option<String> {
    let data: Value =
        serde_json::from_slice(&std::fs::read(std::env::var("ORBITA_FCM_ACCOUNT").ok()?).ok()?)
            .ok()?;
    let key = PKey::private_key_from_pem(data["private_key"].as_str()?.as_bytes()).ok()?;
    let mut signer = Signer::new(MessageDigest::sha256(), &key).ok()?;
    let url = "https://oauth2.googleapis.com/token";
    let t = now() / 1000;
    let claims = json!({"iss":data["client_email"],"scope":"https://www.googleapis.com/auth/firebase.messaging","aud":url,"iat":t,"exp":t+3600});
    let raw = format!(
        "{}.{}",
        B.encode(br#"{"alg":"RS256","typ":"JWT"}"#),
        B.encode(claims.to_string())
    );
    signer.update(raw.as_bytes()).ok()?;
    let jwt = format!("{raw}.{}", B.encode(signer.sign_to_vec().ok()?));
    let (_, body) = post(
        url,
        &format!(
            "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={jwt}"
        ),
        None,
    )?;
    Some(body["access_token"].as_str()?.to_owned())
}
#[derive(Default)]
pub struct Client {
    access: String,
    until: i64,
}
impl Client {
    pub fn send(&mut self, device: &str) -> Option<u16> {
        if !token(device) {
            return Some(400);
        }
        let project = config()?["projectId"].as_str()?;
        if self.until <= now() {
            self.access = oauth()?;
            self.until = now() + 3000000;
        }
        let payload = json!({"message":{"token":device,"data":{"orbita":"1"},"android":{"ttl":"60s","priority":"HIGH","collapse_key":"orbita-inbox"}}});
        let (status, response) = post(
            &format!("https://fcm.googleapis.com/v1/projects/{project}/messages:send"),
            &payload.to_string(),
            Some(&self.access),
        )?;
        if status == 401 {
            self.until = 0;
            return Some(503);
        }
        if status == 404
            && !response["error"]["details"]
                .as_array()
                .is_some_and(|ds| ds.iter().any(|d| d["errorCode"] == "UNREGISTERED"))
        {
            return Some(400);
        }
        Some(status)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publish_client_fields_only() {
        let cfg = json!({"project_info":{"project_id":"test-app","project_number":"123"},"private_key":"never","client":[{"client_info":{"android_client_info":{"package_name":"site.orbita.client"},"mobilesdk_app_id":"app"},"api_key":[{"current_key":"android"}]}]});
        assert_eq!(
            public(&cfg, "test-app").unwrap(),
            json!({"projectId":"test-app","appId":"app","apiKey":"android","senderId":"123"})
        );
        assert!(public(&cfg, "other").is_none());
        assert!(!token("bad\nvalue"));
        assert!(token(&"x".repeat(90)));
    }
}
