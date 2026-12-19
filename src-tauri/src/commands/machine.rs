//! Cấu hình riêng của từng máy tính: kiểu bãi, làn máy này phụ trách, vai trò trong mạng LAN.
//! Lưu ở DB của chính máy này (máy con cũng có DB cục bộ cho cấu hình máy + đầu đọc).

use crate::db::repo;
use crate::domain::{audit, auth};
use crate::error::{AppError, Result};
use crate::state::AppState;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Clone, Serialize, Deserialize)]
pub struct MachineConfig {
    /// one_shared | one_split | two_shared | two_split (1 hoặc 2 cặp làn; chung 1 máy hoặc chia nhiều máy).
    pub kind: String,
    /// Kiểu chia máy: one_split -> entry | exit; two_split -> entries | exits | gate1 | gate2. Kiểu chung máy: rỗng.
    pub part: String,
    /// standalone | server | client. Kiểu chung máy luôn là standalone.
    pub role: String,
    /// IP máy chủ (khi role = client).
    pub server: String,
}

impl Default for MachineConfig {
    fn default() -> Self {
        Self { kind: "one_shared".into(), part: String::new(), role: "standalone".into(), server: String::new() }
    }
}

impl MachineConfig {
    fn validate(mut self) -> Result<Self> {
        let parts: &[&str] = match self.kind.as_str() {
            "one_shared" | "two_shared" => &[""],
            "one_split" => &["entry", "exit"],
            "two_split" => &["entries", "exits", "gate1", "gate2"],
            _ => return Err(AppError::msg("Kiểu bãi không hợp lệ")),
        };
        if !parts.contains(&self.part.as_str()) {
            return Err(AppError::msg("Chọn làn mà máy này phụ trách"));
        }
        if self.part.is_empty() {
            self.role = "standalone".into();
        } else if !["server", "client"].contains(&self.role.as_str()) {
            return Err(AppError::msg("Chọn máy này là máy chủ hay máy con"));
        }
        self.server = self.server.trim().to_string();
        if self.role == "client" && self.server.is_empty() {
            return Err(AppError::msg("Nhập IP máy chủ"));
        }
        if self.role != "client" {
            self.server.clear();
        }
        Ok(self)
    }
}

pub fn load(conn: &Connection) -> Result<MachineConfig> {
    Ok(repo::get_config(conn, "machine")?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

/// IP LAN của máy này (để nhập vào máy con). Không gửi gói tin nào: UDP connect chỉ chọn đường đi.
fn local_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

/// Không cần đăng nhập: giao diện cần biết vai trò máy ngay lúc khởi động.
#[tauri::command]
pub fn get_machine_config(state: State<'_, AppState>) -> Result<serde_json::Value> {
    let cfg = load(&state.db())?;
    let mut v = serde_json::to_value(cfg).map_err(|e| AppError::Other(e.to_string()))?;
    v["local_ip"] = serde_json::json!(local_ip());
    Ok(v)
}

/// Quản lý mới được đổi; riêng máy mới cài (chưa có tài khoản nào trên máy) được đặt làm máy con
/// trước khi đăng nhập, vì tài khoản nằm ở máy chủ. Đổi vai trò cần khởi động lại ứng dụng.
#[tauri::command]
pub fn set_machine_config(state: State<'_, AppState>, config: MachineConfig) -> Result<()> {
    let actor = match state.require_manager() {
        Ok(op) => Some(op.id),
        Err(e) if auth::has_any_operator(&state.db())? => return Err(e),
        Err(_) => None,
    };
    let cfg = config.validate()?;
    let conn = state.db();
    let json = serde_json::to_string(&cfg).map_err(|e| AppError::Other(e.to_string()))?;
    repo::set_config(&conn, "machine", &json)?;
    audit::log(&conn, None, actor.as_deref(), "machine_config", Some(serde_json::json!(cfg)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(kind: &str, part: &str, role: &str, server: &str) -> MachineConfig {
        MachineConfig { kind: kind.into(), part: part.into(), role: role.into(), server: server.into() }
    }

    #[test]
    fn validate_rules() {
        // Chung máy: luôn đứng riêng, bỏ IP.
        let c = cfg("two_shared", "", "client", "1.2.3.4").validate().unwrap();
        assert_eq!((c.role.as_str(), c.server.as_str()), ("standalone", ""));
        // Chia máy: phải chọn phần phụ trách hợp lệ và vai trò.
        assert!(cfg("one_split", "", "server", "").validate().is_err());
        assert!(cfg("one_split", "gate1", "server", "").validate().is_err());
        assert!(cfg("two_split", "exits", "standalone", "").validate().is_err());
        assert!(cfg("two_split", "exits", "client", " ").validate().is_err());
        let c = cfg("two_split", "gate2", "client", " 192.168.1.10 ").validate().unwrap();
        assert_eq!(c.server, "192.168.1.10");
        assert!(cfg("three", "", "", "").validate().is_err());
    }
}
