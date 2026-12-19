use crate::domain::auth::{self, Operator, OperatorRow};
use crate::error::Result;
use crate::state::AppState;
use serde::Deserialize;
use tauri::State;

#[derive(Deserialize)]
pub struct CreateOperatorInput {
    pub username: String,
    pub password: String,
    pub full_name: String,
    pub role: String,
}

#[tauri::command]
pub fn list_operators(state: State<'_, AppState>) -> Result<Vec<OperatorRow>> {
    state.require_manager()?;
    auth::list_operators(&state.db())
}

#[tauri::command]
pub fn create_operator(state: State<'_, AppState>, input: CreateOperatorInput) -> Result<Operator> {
    let me = state.require_manager()?;
    auth::create_operator(&mut state.db(), &me.id, &input.username, &input.password, &input.full_name, &input.role)
}

#[tauri::command]
pub fn set_operator_active(state: State<'_, AppState>, id: String, active: bool) -> Result<()> {
    let me = state.require_manager()?;
    auth::set_operator_active(&mut state.db(), &me.id, &id, active)
}

#[tauri::command]
pub fn delete_operator(state: State<'_, AppState>, id: String) -> Result<()> {
    let me = state.require_manager()?;
    auth::delete_operator(&mut state.db(), &me.id, &id)
}

#[tauri::command]
pub fn reset_operator_password(state: State<'_, AppState>, id: String, password: String) -> Result<()> {
    let me = state.require_manager()?;
    auth::reset_password(&mut state.db(), &me.id, &id, &password)
}
