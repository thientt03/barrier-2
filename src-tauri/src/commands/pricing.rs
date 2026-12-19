use crate::domain::fee::{self, Pricing};
use crate::error::Result;
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub fn get_pricing(state: State<'_, AppState>) -> Result<Pricing> {
    state.require_manager()?;
    fee::get_pricing(&state.db())
}

#[tauri::command]
pub fn save_pricing(state: State<'_, AppState>, pricing: Pricing) -> Result<()> {
    let me = state.require_manager()?;
    fee::save_pricing(&mut state.db(), &me.id, &pricing)
}
