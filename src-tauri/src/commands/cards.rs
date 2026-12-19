use crate::domain::audit;
use crate::db::repo::{self, Card};
use crate::error::{AppError, Result};
use crate::state::AppState;
use rusqlite::params;
use serde::Deserialize;
use tauri::State;

#[derive(Deserialize)]
pub struct CreateCardInput {
    pub id: String,
    pub display_code: String,
    pub notes: Option<String>,
}

#[tauri::command]
pub fn list_cards(state: State<'_, AppState>) -> Result<Vec<Card>> {
    state.require_manager()?;
    repo::list_cards(&state.db())
}

#[tauri::command]
pub fn set_card_blocked(state: State<'_, AppState>, card_id: String, blocked: bool) -> Result<()> {
    let op = state.require_manager()?;
    crate::domain::cards::set_card_blocked(&mut state.db(), &op.id, &card_id, blocked)
}

/// Đăng ký thẻ mới. Thẻ mới luôn là thẻ khách vãng lai; gắn cho khách hợp đồng ở tab Khách HĐ.
#[tauri::command]
pub fn create_card(state: State<'_, AppState>, input: CreateCardInput) -> Result<Card> {
    let op = state.require_manager()?;

    let id = input.id.trim().to_uppercase();
    let display_code = input.display_code.trim().to_string();
    if id.is_empty() || display_code.is_empty() {
        return Err(AppError::msg("Vui lòng nhập mã thẻ (hex) và mã in trên thẻ"));
    }
    let notes = input.notes.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());

    let mut conn = state.db();
    if repo::display_code_exists(&conn, &id)? || repo::display_code_exists(&conn, &display_code)? {
        return Err(AppError::msg("Mã thẻ hoặc mã in trên thẻ đã tồn tại"));
    }
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO cards (id, card_type, display_code, notes) VALUES (?1, 'guest', ?2, ?3)",
        params![id, display_code, notes],
    )?;
    audit::log(&tx, None, Some(&op.id), "card_create", Some(serde_json::json!({ "card_id": id })))?;
    tx.commit()?;
    repo::find_card(&conn, &id)?.ok_or_else(|| AppError::Other("không đọc lại được thẻ vừa tạo".into()))
}
