use super::LANES;
use crate::db::repo;
use crate::domain::audit;
use crate::error::{AppError, Result};
use crate::hardware::dahua::CamConfig;
use crate::state::{data_url, AppState};
use rusqlite::Connection;
use std::collections::BTreeMap;
use tauri::State;

/// Mỗi làn 2 camera: [biển số, người lái]. Lưu ở DB máy chủ (dùng chung cho mọi máy).
pub type Cameras = BTreeMap<String, [CamConfig; 2]>;

pub fn load(conn: &Connection) -> Result<Cameras> {
    let mut cams: Cameras = match repo::get_config(conn, "cameras")? {
        Some(v) => serde_json::from_str(&v).map_err(|e| AppError::Other(e.to_string()))?,
        None => BTreeMap::new(),
    };
    for l in LANES {
        cams.entry(l.to_string()).or_default();
    }
    Ok(cams)
}

#[tauri::command]
pub fn get_camera_config(state: State<'_, AppState>) -> Result<Cameras> {
    state.require_manager()?;
    load(&state.db())
}

#[tauri::command]
pub fn set_camera_config(state: State<'_, AppState>, cameras: Cameras) -> Result<()> {
    let op = state.require_manager()?;
    if cameras.keys().any(|k| !LANES.contains(&k.as_str())) {
        return Err(AppError::msg("Làn không hợp lệ"));
    }
    let conn = state.db();
    let json = serde_json::to_string(&cameras).map_err(|e| AppError::Other(e.to_string()))?;
    repo::set_config(&conn, "cameras", &json)?;
    // Không ghi mật khẩu camera vào nhật ký.
    let ips: BTreeMap<_, _> = cameras.iter().map(|(l, c)| (l, [&c[0].ip, &c[1].ip])).collect();
    audit::log(&conn, None, Some(&op.id), "camera_config", Some(serde_json::json!(ips)))
}

/// Chụp thử 1 camera theo cấu hình đang nhập (chưa cần lưu). Trả về ảnh dạng data URL.
#[tauri::command(async)]
pub fn test_camera(state: State<'_, AppState>, cam: CamConfig) -> Result<String> {
    state.require_manager()?;
    if cam.ip.trim().is_empty() {
        return Err(AppError::msg("Chưa nhập IP camera"));
    }
    use crate::hardware::Camera;
    Ok(data_url(&crate::hardware::dahua::DahuaCamera(cam).capture_snapshot("")?))
}
