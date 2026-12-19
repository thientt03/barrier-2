use crate::domain::customers::{self, Customer, CustomerInput};
use crate::error::Result;
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub fn list_customers(state: State<'_, AppState>) -> Result<Vec<Customer>> {
    state.require_manager()?;
    customers::list_customers(&state.db())
}

/// id trống = tạo khách mới.
#[tauri::command]
pub fn save_customer(state: State<'_, AppState>, id: Option<String>, input: CustomerInput) -> Result<String> {
    let me = state.require_manager()?;
    customers::save_customer(&mut state.db(), &me.id, id.as_deref(), &input)
}

#[tauri::command]
pub fn assign_card(
    state: State<'_, AppState>,
    customer_id: String,
    card_code: String,
    plate: Option<String>,
    vehicle_type: String,
) -> Result<()> {
    let me = state.require_manager()?;
    customers::assign_card(&mut state.db(), &me.id, &customer_id, &card_code, plate.as_deref(), &vehicle_type)
}

#[tauri::command]
pub fn unassign_card(state: State<'_, AppState>, card_id: String) -> Result<()> {
    let me = state.require_manager()?;
    customers::unassign_card(&mut state.db(), &me.id, &card_id)
}
