use super::LANES;
use crate::db::repo;
use crate::domain::audit;
use crate::error::{AppError, Result};
use crate::hardware::serial_reader::{self, Emit, ReaderEvent};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

const BAUDS: [u32; 6] = [2400, 4800, 9600, 19200, 38400, 115200];
const DEFAULT_BAUD: u32 = 9600;

fn port_key(lane: &str) -> String {
    format!("card_reader_{lane}_port")
}

/// Cấu hình đầu đọc lưu ở DB của CHÍNH máy cắm đầu đọc (kể cả khi máy là máy con).
#[derive(Serialize, Deserialize)]
pub struct ReaderConfig {
    /// Cổng theo làn. Rỗng = không dùng cổng serial (đầu đọc USB HID giả lập bàn phím thì không cần cấu hình).
    pub ports: BTreeMap<String, String>,
    pub baud: u32,
}

fn read_config(state: &AppState) -> Result<ReaderConfig> {
    let conn = state.db();
    let mut ports = BTreeMap::new();
    for l in LANES {
        // Bản cũ chỉ có 1 làn vào/ra, lưu khóa "entry"/"exit" -> dùng cho làn 1.
        let old = match l { "entry1" => repo::get_config(&conn, &port_key("entry"))?, "exit1" => repo::get_config(&conn, &port_key("exit"))?, _ => None };
        ports.insert(l.to_string(), repo::get_config(&conn, &port_key(l))?.or(old).unwrap_or_default());
    }
    let baud = repo::get_config(&conn, "card_reader_baud")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_BAUD);
    Ok(ReaderConfig { ports, baud })
}

/// Mở lại các đầu đọc theo cấu hình hiện tại. Sự kiện gửi sang giao diện:
/// `card-tapped` {lane, card_id} và `reader-status` {lane, connected}.
pub fn restart_readers(app: &AppHandle, state: &AppState) -> Result<()> {
    let cfg = read_config(state)?;
    let handle = app.clone();
    let emit: Emit = Arc::new(move |lane, ev| {
        let _ = match ev {
            ReaderEvent::Card(card_id) => handle
                .emit("card-tapped", serde_json::json!({ "lane": lane, "card_id": card_id })),
            ReaderEvent::Status(connected) => {
                handle.state::<AppState>().set_reader_status(lane, connected);
                handle.emit("reader-status", serde_json::json!({ "lane": lane, "connected": connected }))
            }
        };
    });
    for l in LANES {
        let port = cfg.ports.get(l).map(String::as_str).unwrap_or_default();
        let reader = (!port.is_empty()).then(|| serial_reader::spawn(l, port, cfg.baud, emit.clone()));
        state.set_reader(l, reader);
    }
    Ok(())
}

/// Gọi lúc khởi động app. Lỗi cấu hình không được làm app không mở được.
pub fn start_on_boot(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Err(e) = restart_readers(app, &state) {
        eprintln!("không khởi động được đầu đọc thẻ: {e}");
    }
}

/// Trạng thái hiện tại cho thanh trạng thái ở màn bốt.
/// Mỗi làn: null = không cấu hình cổng serial (đầu đọc USB HID), true/false = đã/mất kết nối.
/// Lệnh cục bộ: máy con không có phiên đăng nhập tại chỗ chắc chắn, nên chỉ đọc trạng thái, không cần quyền.
#[tauri::command]
pub fn reader_status(state: State<'_, AppState>) -> BTreeMap<String, Option<bool>> {
    LANES.iter().map(|l| (l.to_string(), state.reader_status(l))).collect()
}

#[tauri::command]
pub fn list_serial_ports(state: State<'_, AppState>) -> Result<Vec<String>> {
    state.require_manager()?;
    Ok(serial_reader::list_ports())
}

#[tauri::command]
pub fn get_reader_config(state: State<'_, AppState>) -> Result<ReaderConfig> {
    state.require_manager()?;
    read_config(&state)
}

#[tauri::command]
pub fn set_reader_config(app: AppHandle, state: State<'_, AppState>, input: ReaderConfig) -> Result<()> {
    let op = state.require_manager()?;
    if !BAUDS.contains(&input.baud) {
        return Err(AppError::msg("Tốc độ baud không hợp lệ"));
    }
    let mut ports = BTreeMap::new();
    for l in LANES {
        let p = input.ports.get(l).map(|p| p.trim()).unwrap_or_default();
        if !p.is_empty() && ports.values().any(|v| v == &p) {
            return Err(AppError::msg(format!("Hai làn không thể dùng chung cổng {p}")));
        }
        ports.insert(l, p);
    }
    {
        let conn = state.db();
        for (l, p) in &ports {
            repo::set_config(&conn, &port_key(l), p)?;
        }
        repo::set_config(&conn, "card_reader_baud", &input.baud.to_string())?;
        audit::log(
            &conn,
            None,
            Some(&op.id),
            "config_change",
            Some(serde_json::json!({ "ports": ports, "baud": input.baud })),
        )?;
    }
    restart_readers(&app, &state)
}

