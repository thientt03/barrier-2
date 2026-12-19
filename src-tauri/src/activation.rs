//! Key kích hoạt offline (spec 10.5).
//! Key = Base32(chữ ký Ed25519 64 byte || tên tòa nhà UTF-8), ký trên chuỗi `v1|<mã máy>|<tên tòa nhà>`.
//! App chỉ giữ public key; private key nằm ở máy vendor (tool `keygen`).

use data_encoding::BASE32_NOPAD;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

/// Public key của vendor. Thay bằng kết quả `cargo run --example keygen -- init`.
const PUBLIC_KEY: [u8; 32] = [220, 159, 84, 99, 2, 189, 210, 234, 131, 253, 187, 67, 155, 116, 62, 12, 201, 4, 163, 84, 80, 115, 189, 6, 179, 158, 213, 216, 17, 76, 171, 198];

fn message(machine: &str, name: &str) -> String {
    format!("v1|{machine}|{name}")
}

fn group(s: &str, n: usize) -> String {
    s.as_bytes().chunks(n).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("-")
}

/// Mã máy 16 ký tự dạng `ABCD-EFGH-JKLM-NPQR`, suy ra từ ID hệ điều hành.
pub fn machine_code() -> Result<String, String> {
    let raw = raw_machine_id().map_err(|e| format!("Không đọc được mã máy: {e}"))?;
    let raw = raw.trim().to_lowercase();
    if raw.is_empty() {
        return Err("Không đọc được mã máy: ID hệ điều hành rỗng".into());
    }
    let hash = Sha256::digest(raw.as_bytes());
    Ok(group(&BASE32_NOPAD.encode(&hash[..10]), 4))
}

/// Tạo key cho một máy. Chỉ tool `keygen` của vendor gọi hàm này.
pub fn issue(signing: &SigningKey, machine: &str, name: &str) -> String {
    let name = name.trim();
    let mut bytes = signing.sign(message(machine, name).as_bytes()).to_bytes().to_vec();
    bytes.extend_from_slice(name.as_bytes());
    group(&BASE32_NOPAD.encode(&bytes), 5)
}

/// Trả về tên tòa nhà nếu key hợp lệ cho máy này.
pub fn verify(machine: &str, key: &str) -> Option<String> {
    verify_with(&VerifyingKey::from_bytes(&PUBLIC_KEY).ok()?, machine, key)
}

fn verify_with(pk: &VerifyingKey, machine: &str, key: &str) -> Option<String> {
    // Bỏ dấu gạch, khoảng trắng, xuống dòng khi khách dán từ Zalo.
    let clean: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let bytes = BASE32_NOPAD.decode(clean.to_uppercase().as_bytes()).ok()?;
    if bytes.len() <= 64 {
        return None;
    }
    let (sig, name) = bytes.split_at(64);
    let name = std::str::from_utf8(name).ok()?;
    let sig = Signature::from_bytes(sig.try_into().ok()?);
    pk.verify_strict(message(machine, name).as_bytes(), &sig).ok()?;
    Some(name.to_string())
}

#[cfg(target_os = "windows")]
fn raw_machine_id() -> std::io::Result<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args(["query", r"HKLM\SOFTWARE\Microsoft\Cryptography", "/v", "MachineGuid"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|l| l.contains("MachineGuid"))
        .and_then(|l| l.split_whitespace().last())
        .unwrap_or_default()
        .to_string())
}

#[cfg(target_os = "linux")]
fn raw_machine_id() -> std::io::Result<String> {
    std::fs::read_to_string("/etc/machine-id")
        .or_else(|_| std::fs::read_to_string("/var/lib/dbus/machine-id"))
}

#[cfg(target_os = "macos")]
fn raw_machine_id() -> std::io::Result<String> {
    let out = std::process::Command::new("ioreg").args(["-rd1", "-c", "IOPlatformExpertDevice"]).output()?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|l| l.contains("IOPlatformUUID"))
        .and_then(|l| l.split('"').nth(3))
        .unwrap_or_default()
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> (SigningKey, VerifyingKey) {
        let sk = SigningKey::from_bytes(&[7; 32]);
        let pk = sk.verifying_key();
        (sk, pk)
    }

    #[test]
    fn roundtrip_and_tamper() {
        let (sk, pk) = keys();
        let key = issue(&sk, "ABCD-EFGH-JKLM-NPQR", "  Chung cư ABC ");
        assert_eq!(verify_with(&pk, "ABCD-EFGH-JKLM-NPQR", &key).as_deref(), Some("Chung cư ABC"));
        // Dán kèm xuống dòng, chữ thường, không gạch vẫn nhận.
        let messy = format!(" {}\n", key.replace('-', "").to_lowercase());
        assert!(verify_with(&pk, "ABCD-EFGH-JKLM-NPQR", &messy).is_some());
        // Sai máy, sửa tên, key rác, key của vendor khác đều bị từ chối.
        assert!(verify_with(&pk, "ZZZZ-EFGH-JKLM-NPQR", &key).is_none());
        let mut b = BASE32_NOPAD.decode(key.replace('-', "").as_bytes()).unwrap();
        *b.last_mut().unwrap() ^= 1;
        assert!(verify_with(&pk, "ABCD-EFGH-JKLM-NPQR", &BASE32_NOPAD.encode(&b)).is_none());
        assert!(verify_with(&pk, "ABCD-EFGH-JKLM-NPQR", "abc").is_none());
        let other = SigningKey::from_bytes(&[8; 32]).verifying_key();
        assert!(verify_with(&other, "ABCD-EFGH-JKLM-NPQR", &key).is_none());
    }

    #[test]
    fn machine_code_is_stable() {
        let a = machine_code().unwrap();
        assert_eq!(a, machine_code().unwrap());
        assert_eq!(a.len(), 19);
    }
}
