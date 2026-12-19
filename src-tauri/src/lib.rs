pub mod activation;
mod commands;
mod domain;
mod db;
mod error;
mod hardware;
mod lan;
mod ocr;
mod state;
mod util;

use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            ocr::warm_up();
            let dir = app.path().app_data_dir()?;
            app.manage(AppState::init(dir)?);
            commands::reader::start_on_boot(app.handle());
            let role = commands::machine::load(&app.state::<AppState>().db())?.role;
            if role == "server" {
                lan::start_server(app.handle().clone());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::activation::activation_status,
            commands::activation::activate,
            commands::auth::needs_setup,
            commands::auth::setup_first_manager,
            commands::auth::login,
            commands::auth::logout,
            commands::auth::current_user,
            commands::operators::list_operators,
            commands::operators::create_operator,
            commands::operators::set_operator_active,
            commands::operators::reset_operator_password,
            commands::operators::delete_operator,
            commands::cards::set_card_blocked,
            commands::pricing::get_pricing,
            commands::pricing::save_pricing,
            commands::customers::list_customers,
            commands::customers::save_customer,
            commands::customers::assign_card,
            commands::customers::unassign_card,
            commands::cards::list_cards,
            commands::cards::create_card,
            commands::entry::prepare_entry,
            commands::entry::recapture,
            commands::entry::cancel_pending,
            commands::entry::confirm_entry,
            commands::exit::prepare_exit,
            commands::exit::confirm_exit,
            commands::exit::refuse_exit,
            commands::reader::reader_status,
            commands::reader::list_serial_ports,
            commands::reader::get_reader_config,
            commands::reader::set_reader_config,
            commands::camera::get_camera_config,
            commands::camera::set_camera_config,
            commands::camera::test_camera,
            commands::machine::get_machine_config,
            commands::machine::set_machine_config,
            lan::remote_call,
        ])
        .run(tauri::generate_context!())
        .expect("không khởi động được ứng dụng");
}
