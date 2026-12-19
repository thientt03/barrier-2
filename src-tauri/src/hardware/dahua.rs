//! Camera Dahua: lấy ảnh qua HTTP snapshot (`/cgi-bin/snapshot.cgi`), xác thực Digest (mặc định của Dahua).

use super::Camera;
use crate::error::{AppError, Result};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::time::Duration;

const URI: &str = "/cgi-bin/snapshot.cgi?channel=1";
const MAX_JPEG: u64 = 10 * 1024 * 1024;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct CamConfig {
    /// IP camera, có thể kèm cổng (VD 192.168.1.64 hoặc 192.168.1.64:8080). Rỗng = chưa cấu hình.
    pub ip: String,
    pub user: String,
    pub password: String,
}

pub struct DahuaCamera(pub CamConfig);

impl Camera for DahuaCamera {
    fn capture_snapshot(&self, _lane: &str) -> Result<Vec<u8>> {
        let c = &self.0;
        let url = format!("http://{}{URI}", c.ip.trim());
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).build();
        let fail = |e: ureq::Error| AppError::msg(format!("Không chụp được camera {}: {e}", c.ip.trim()));
        let resp = match agent.get(&url).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(401, r)) => {
                let challenge = r.header("WWW-Authenticate").unwrap_or_default().to_string();
                let auth = authorization(&challenge, &c.user, &c.password, &cnonce())
                    .ok_or_else(|| AppError::msg("Camera yêu cầu kiểu xác thực không hỗ trợ"))?;
                agent.get(&url).set("Authorization", &auth).call().map_err(|e| match e {
                    ureq::Error::Status(401, _) => AppError::msg(format!("Sai tài khoản/mật khẩu camera {}", c.ip.trim())),
                    e => fail(e),
                })?
            }
            Err(e) => return Err(fail(e)),
        };
        let mut buf = Vec::new();
        resp.into_reader().take(MAX_JPEG).read_to_end(&mut buf)?;
        if !buf.starts_with(&[0xFF, 0xD8]) {
            return Err(AppError::msg(format!("Camera {} không trả về ảnh JPEG", c.ip.trim())));
        }
        Ok(buf)
    }
}

fn cnonce() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..16].to_string()
}

fn md5_hex(s: &str) -> String {
    Md5::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Giá trị header Authorization cho thử thách `WWW-Authenticate` (Digest hoặc Basic).
fn authorization(challenge: &str, user: &str, pass: &str, cnonce: &str) -> Option<String> {
    use base64::Engine;
    let (scheme, rest) = challenge.trim().split_once(' ').unwrap_or((challenge.trim(), ""));
    if scheme.eq_ignore_ascii_case("Basic") {
        return Some(format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"))));
    }
    if !scheme.eq_ignore_ascii_case("Digest") {
        return None;
    }
    let param = |k: &str| {
        rest.split(',').find_map(|p| {
            let (key, v) = p.trim().split_once('=')?;
            key.trim().eq_ignore_ascii_case(k).then(|| v.trim().trim_matches('"').to_string())
        })
    };
    let (realm, nonce) = (param("realm")?, param("nonce")?);
    let ha1 = md5_hex(&format!("{user}:{realm}:{pass}"));
    let ha2 = md5_hex(&format!("GET:{URI}"));
    let qop_auth = param("qop").is_some_and(|q| q.split(',').any(|x| x.trim() == "auth"));
    let mut h = format!(r#"Digest username="{user}", realm="{realm}", nonce="{nonce}", uri="{URI}""#);
    if qop_auth {
        let resp = md5_hex(&format!("{ha1}:{nonce}:00000001:{cnonce}:auth:{ha2}"));
        h += &format!(r#", qop=auth, nc=00000001, cnonce="{cnonce}", response="{resp}""#);
    } else {
        h += &format!(r#", response="{}""#, md5_hex(&format!("{ha1}:{nonce}:{ha2}")));
    }
    if let Some(o) = param("opaque") {
        h += &format!(r#", opaque="{o}""#);
    }
    Some(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_matches_known_vector() {
        // Cùng công thức RFC 2617 (ví dụ Mufasa), tính lại với URI snapshot của Dahua.
        let ch = r#"Digest realm="testrealm@host.com", qop="auth,auth-int", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093", opaque="5ccc069c403ebaf9f0171e9517f40e41""#;
        let h = authorization(ch, "Mufasa", "Circle Of Life", "0a4f113b").unwrap();
        let ha1 = md5_hex("Mufasa:testrealm@host.com:Circle Of Life");
        assert_eq!(ha1, "939e7578ed9e3c518a452acee763bce9"); // HA1 của ví dụ RFC 2617
        let want = md5_hex(&format!("{ha1}:dcd98b7102dd2f0e8b11d0f600bfb0c093:00000001:0a4f113b:auth:{}", md5_hex(&format!("GET:{URI}"))));
        assert!(h.contains(&format!(r#"response="{want}""#)), "{h}");
        assert!(h.contains(r#"opaque="5ccc069c403ebaf9f0171e9517f40e41""#));
        assert!(h.contains("qop=auth, nc=00000001"));
    }

    #[test]
    fn basic_and_unknown() {
        assert_eq!(authorization("Basic realm=\"x\"", "admin", "pw", "c").unwrap(), "Basic YWRtaW46cHc=");
        assert!(authorization("NTLM", "a", "b", "c").is_none());
    }
}
