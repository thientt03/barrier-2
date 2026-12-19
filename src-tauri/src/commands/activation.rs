use crate::activation;
use crate::db::repo;
use crate::domain::audit;
use crate::error::{AppError, Result};
use crate::state::AppState;
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
pub struct ActivationStatus {
    pub machine_code: Option<String>,
    /// Lỗi đọc mã máy (máy này không kích hoạt được).
    pub error: Option<String>,
    /// Có giá trị = đã kích hoạt.
    pub building_name: Option<String>,
}

#[tauri::command]
pub fn activation_status(state: State<'_, AppState>) -> ActivationStatus {
    ActivationStatus {
        machine_code: state.machine_code.clone().ok(),
        error: state.machine_code.clone().err(),
        building_name: state.building_name(),
    }
}

#[tauri::command]
pub fn activate(state: State<'_, AppState>, key: String) -> Result<ActivationStatus> {
    let machine = state.machine_code.as_ref().map_err(AppError::msg)?;
    let name = activation::verify(machine, &key)
        .ok_or_else(|| AppError::msg("Key kích hoạt không hợp lệ cho máy này"))?;
    {
        let db = state.db();
        repo::set_config(&db, "activation_key", key.trim())?;
        audit::log(&db, None, None, "activate", Some(serde_json::json!({ "machine_code": machine, "building_name": name })))?;
    }
    state.set_building_name(name);
    Ok(activation_status(state))
}
