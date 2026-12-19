//! Kết nối LAN: 1 máy chủ giữ DB + ảnh + cấu hình camera; máy con gửi mọi lệnh dữ liệu sang máy chủ.
//! Đầu đọc thẻ, kích hoạt, cấu hình máy vẫn xử lý tại chỗ trên từng máy.
//!
//! Giao thức: POST http://<máy chủ>:7788/call, header `X-Session: <mã phiên máy con>`,
//! thân `{"cmd": "...", "args": {...}}` (tên tham số giống lệnh Tauri từ giao diện),
//! trả `{"ok": <kết quả>}` hoặc `{"err": "<thông báo>"}`.

use crate::commands::{auth, camera, cards, customers, entry, exit, machine, operators, pricing};
use crate::domain::auth::Operator;
use crate::error::{AppError, Result};
use crate::state::{with_session, AppState};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::io::Read;
use std::time::Duration;
use tauri::{AppHandle, Manager, Runtime};

pub const PORT: u16 = 7788;
const MAX_BODY: u64 = 1024 * 1024;

pub fn start_server<R: Runtime>(app: AppHandle<R>) {
    std::thread::spawn(move || {
        let server = match tiny_http::Server::http(("0.0.0.0", PORT)) {
            Ok(s) => s,
            Err(e) => return eprintln!("không mở được cổng LAN {PORT}: {e}"),
        };
        for req in server.incoming_requests() {
            let app = app.clone();
            // Mỗi yêu cầu 1 luồng: một làn đang chờ camera không chặn làn khác.
            std::thread::spawn(move || handle(&app, req));
        }
    });
}

fn handle<R: Runtime>(app: &AppHandle<R>, mut req: tiny_http::Request) {
    let session = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("X-Session"))
        .map(|h| h.value.as_str().to_string())
        .filter(|s| !s.is_empty() && s.len() <= 64);
    let body = if req.method() != &tiny_http::Method::Post || req.url() != "/call" {
        json!({ "err": "Yêu cầu không hợp lệ" })
    } else if let Some(session) = session {
        let mut raw = String::new();
        match req.as_reader().take(MAX_BODY).read_to_string(&mut raw) {
            Ok(_) => match serde_json::from_str::<Value>(&raw) {
                Ok(v) => {
                    let (cmd, args) = (v["cmd"].as_str().unwrap_or_default().to_string(), v["args"].clone());
                    match with_session(&session, || dispatch(app, &cmd, &args)) {
                        Ok(v) => json!({ "ok": v }),
                        Err(e) => json!({ "err": e.to_string() }),
                    }
                }
                Err(_) => json!({ "err": "Yêu cầu không hợp lệ" }),
            },
            Err(_) => json!({ "err": "Yêu cầu không hợp lệ" }),
        }
    } else {
        json!({ "err": "Thiếu mã phiên" })
    };
    let resp = tiny_http::Response::from_string(body.to_string())
        .with_header("Content-Type: application/json".parse::<tiny_http::Header>().unwrap());
    let _ = req.respond(resp);
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::msg(format!("Tham số {key} không hợp lệ: {e}")))
}

fn out<T: Serialize>(r: Result<T>) -> Result<Value> {
    serde_json::to_value(r?).map_err(|e| AppError::Other(e.to_string()))
}

/// Các lệnh máy con được gọi. Lệnh cục bộ (kích hoạt, đầu đọc, cấu hình máy) không có ở đây.
fn dispatch<R: Runtime>(app: &AppHandle<R>, cmd: &str, a: &Value) -> Result<Value> {
    let s = || app.state::<AppState>();
    match cmd {
        "needs_setup" => out(auth::needs_setup(s())),
        "setup_first_manager" => out(auth::setup_first_manager(s(), arg(a, "input")?)),
        "login" => out(auth::login(s(), arg(a, "username")?, arg(a, "password")?)),
        "logout" => out(auth::logout(s())),
        "current_user" => out(Ok(auth::current_user(s()))),
        "list_operators" => out(operators::list_operators(s())),
        "create_operator" => out(operators::create_operator(s(), arg(a, "input")?)),
        "set_operator_active" => out(operators::set_operator_active(s(), arg(a, "id")?, arg(a, "active")?)),
        "delete_operator" => out(operators::delete_operator(s(), arg(a, "id")?)),
        "reset_operator_password" => out(operators::reset_operator_password(s(), arg(a, "id")?, arg(a, "password")?)),
        "list_customers" => out(customers::list_customers(s())),
        "save_customer" => out(customers::save_customer(s(), arg(a, "id")?, arg(a, "input")?)),
        "assign_card" => out(customers::assign_card(
            s(),
            arg(a, "customerId")?,
            arg(a, "cardCode")?,
            arg(a, "plate")?,
            arg(a, "vehicleType")?,
        )),
        "unassign_card" => out(customers::unassign_card(s(), arg(a, "cardId")?)),
        "list_cards" => out(cards::list_cards(s())),
        "set_card_blocked" => out(cards::set_card_blocked(s(), arg(a, "cardId")?, arg(a, "blocked")?)),
        "create_card" => out(cards::create_card(s(), arg(a, "input")?)),
        "get_pricing" => out(pricing::get_pricing(s())),
        "save_pricing" => out(pricing::save_pricing(s(), arg(a, "pricing")?)),
        "get_camera_config" => out(camera::get_camera_config(s())),
        "set_camera_config" => out(camera::set_camera_config(s(), arg(a, "cameras")?)),
        "test_camera" => out(camera::test_camera(s(), arg(a, "cam")?)),
        "prepare_entry" => out(entry::prepare_entry(s(), arg(a, "cardCode")?, arg(a, "lane")?)),
        "confirm_entry" => out(entry::confirm_entry(s(), arg(a, "lane")?, arg(a, "plate")?, arg(a, "vehicleType")?)),
        "recapture" => out(entry::recapture(s(), arg(a, "lane")?)),
        "cancel_pending" => out(entry::cancel_pending(s(), arg(a, "lane")?)),
        "prepare_exit" => out(exit::prepare_exit(s(), arg(a, "cardCode")?, arg(a, "lane")?)),
        "confirm_exit" => out(exit::confirm_exit(s(), arg(a, "lane")?, arg(a, "plate")?)),
        "refuse_exit" => out(exit::refuse_exit(s(), arg(a, "lane")?)),
        _ => Err(AppError::msg(format!("Lệnh không hỗ trợ qua mạng: {cmd}"))),
    }
}

/// Máy con: gửi 1 lệnh sang máy chủ. Đăng nhập/đăng xuất thành công thì ghi nhận cả tại chỗ,
/// để các lệnh cục bộ cần quyền quản lý (cấu hình đầu đọc, cấu hình máy) dùng được.
#[tauri::command(async)]
pub fn remote_call(state: tauri::State<'_, AppState>, cmd: String, args: Value) -> Result<Value> {
    let server = machine::load(&state.db())?.server;
    if server.is_empty() {
        return Err(AppError::msg("Máy này chưa được cấu hình máy chủ"));
    }
    let url = format!("http://{server}:{PORT}/call");
    let resp = ureq::post(&url)
        .timeout(Duration::from_secs(20))
        .set("X-Session", &state.client_session)
        .send_json(json!({ "cmd": cmd, "args": args }))
        .map_err(|e| AppError::msg(format!("Không kết nối được máy chủ {server}: {e}")))?;
    let body: Value = resp.into_json()?;
    if let Some(err) = body.get("err") {
        return Err(AppError::msg(err.as_str().unwrap_or("Lỗi máy chủ")));
    }
    let v = body.get("ok").cloned().unwrap_or(Value::Null);
    match cmd.as_str() {
        "login" | "setup_first_manager" => state.set_user(serde_json::from_value::<Operator>(v.clone()).ok()),
        "logout" => state.set_user(None),
        _ => {}
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(session: &str, cmd: &str, args: Value) -> Value {
        ureq::post(&format!("http://127.0.0.1:{PORT}/call"))
            .set("X-Session", session)
            .send_json(json!({ "cmd": cmd, "args": args }))
            .unwrap()
            .into_json()
            .unwrap()
    }

    /// Máy chủ thật trên cổng 7788 + app Tauri giả lập: máy con đăng nhập, cho 1 xe vào rồi ra.
    #[test]
    fn client_flow_over_http() {
        let dir = std::env::temp_dir().join(format!("parking-lan-{}", uuid::Uuid::new_v4()));
        let state = AppState::init(dir.clone()).unwrap();
        state.set_building_name("Test".into());
        crate::domain::auth::create_first_manager(&mut state.db(), "admin", "matkhau123", "Quản lý").unwrap();
        let app = tauri::test::mock_app();
        app.manage(state);
        start_server(app.handle().clone());
        std::thread::sleep(Duration::from_millis(300));

        let ok = |v: Value| {
            assert!(v.get("err").is_none(), "{v}");
            v["ok"].clone()
        };
        let err = |v: Value| v["err"].as_str().unwrap_or_else(|| panic!("muốn lỗi, nhận {v}")).to_string();

        assert_eq!(ok(call("A", "login", json!({ "username": "admin", "password": "matkhau123" })))["role"], "manager");
        // Phiên B (máy con khác) chưa đăng nhập: không dùng được phiên của A.
        assert!(err(call("B", "list_cards", json!({}))).contains("đăng nhập lại"));

        ok(call("A", "create_card", json!({ "input": { "id": "aa11", "display_code": "T1" } })));
        assert!(err(call("A", "prepare_entry", json!({ "cardCode": "AA11", "lane": "exit1" }))).contains("Làn"));
        let pre = ok(call("A", "prepare_entry", json!({ "cardCode": "AA11", "lane": "entry2" })));
        assert!(pre["photo"].as_str().unwrap().starts_with("data:image/jpeg"));
        ok(call("A", "confirm_entry", json!({ "lane": "entry2", "plate": "29A-123.45", "vehicleType": "motorbike" })));

        let out = ok(call("A", "prepare_exit", json!({ "cardCode": "AA11", "lane": "exit1" })));
        assert_eq!(out["entry_plate"], "29A-123.45");
        assert_eq!(out["fee"], 3000); // xe máy dưới 1 giờ theo bảng giá mặc định
        assert_eq!(ok(call("A", "confirm_exit", json!({ "lane": "exit1", "plate": "29A-123.45" }))), 3000);

        assert!(err(call("A", "activate", json!({ "key": "x" }))).contains("không hỗ trợ"));
        ok(call("A", "logout", json!({})));
        assert!(err(call("A", "list_cards", json!({}))).contains("đăng nhập lại"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
