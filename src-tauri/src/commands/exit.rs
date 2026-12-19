use super::check_lane;
use crate::domain::{audit, session};
use crate::db::repo::Card;
use crate::error::{AppError, Result};
use crate::state::{data_url, AppState, Pending};
use crate::util;
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
pub struct ExitPreview {
    pub lane: String,
    pub card: Card,
    pub entry_time: String,
    pub exit_time: String,
    pub duration_minutes: i64,
    pub fee: i64,
    pub is_free: bool,
    pub entry_photo: Option<String>,
    pub entry_driver_photo: Option<String>,
    pub entry_plate: Option<String>,
    pub exit_photo: String,
    pub exit_driver_photo: String,
    /// Biển số đọc tự động từ ảnh lúc ra (OCR); None nếu không đọc được.
    pub plate_text: Option<String>,
}

/// Bước 1: quẹt thẻ ra -> tìm phiên, chụp ảnh, tính phí. CHƯA ghi DB.
#[tauri::command(async)]
pub fn prepare_exit(state: State<'_, AppState>, card_code: String, lane: String) -> Result<ExitPreview> {
    state.require_user()?;
    check_lane(&lane, "exit")?;

    let at = util::now();
    let (card, sess, duration, fee) = {
        let conn = state.db();
        let (card, sess) = session::find_active_for_exit(&conn, &card_code)?;
        let (duration, fee) = session::compute_exit(&conn, &card, &sess, at)?;
        (card, sess, duration, fee)
    };

    // Ảnh lúc vào có thể thiếu (đã bị xóa tay, hoặc phiên tạo trước khi có camera 2); không chặn việc cho xe ra.
    let load = |rel: &Option<String>| {
        rel.as_ref().and_then(|r| std::fs::read(state.data_dir.join(r)).ok()).map(|b| data_url(&b))
    };
    let (entry_photo, entry_driver_photo) = (load(&sess.entry_photo_path), load(&sess.entry_driver_photo_path));

    let (temps, [plate, driver]) = state.capture_pair(&lane)?;

    let preview = ExitPreview {
        lane: lane.clone(),
        card: card.clone(),
        entry_time: util::fmt(sess.entry_time),
        exit_time: util::fmt(at),
        duration_minutes: duration,
        fee,
        is_free: fee == 0,
        entry_photo,
        entry_driver_photo,
        entry_plate: sess.entry_plate.clone(),
        exit_photo: data_url(&plate),
        exit_driver_photo: data_url(&driver),
        plate_text: crate::ocr::read_plate(&plate),
    };
    state.set_pending(&lane, Pending::Exit { card, session: sess, temps, at, duration, fee });
    Ok(preview)
}

/// Bước 2: bảo vệ bấm "ĐÃ THU TIỀN" (kèm biển số ra nhập tay, có thể trống) -> đóng phiên. Trả về phí đã thu.
#[tauri::command]
pub fn confirm_exit(state: State<'_, AppState>, lane: String, plate: Option<String>) -> Result<i64> {
    let op = state.require_user()?;
    let (sess, temps, at, duration, fee) = match state.take_pending(&lane) {
        Some(Pending::Exit { session, temps, at, duration, fee, .. }) => (session, temps, at, duration, fee),
        Some(other) => {
            other.cleanup();
            return Err(AppError::msg("Không có xe ra đang chờ xác nhận trên làn này"));
        }
        None => return Err(AppError::msg("Không có xe ra đang chờ xác nhận trên làn này")),
    };

    let rels = match state.keep_photos(&temps, at, "exit", &sess.id) {
        Ok(r) => r,
        Err(e) => {
            for t in &temps {
                let _ = std::fs::remove_file(t);
            }
            return Err(e);
        }
    };
    let res = session::complete_session(&mut state.db(), &sess.id, at, &rels, plate.as_deref(), &op.id, duration, fee);
    if let Err(e) = res {
        state.remove_photos(&rels);
        return Err(e);
    }
    Ok(fee)
}

/// Bảo vệ từ chối cho xe ra (khách không trả tiền...). Phiên vẫn đang đỗ; ghi audit `refuse_exit`.
#[tauri::command]
pub fn refuse_exit(state: State<'_, AppState>, lane: String) -> Result<()> {
    let op = state.require_user()?;
    let (sess_id, card_id, fee) = match state.take_pending(&lane) {
        Some(p @ Pending::Exit { .. }) => {
            p.cleanup();
            let Pending::Exit { session, card, fee, .. } = p else { unreachable!() };
            (session.id, card.id, fee)
        }
        Some(other) => {
            other.cleanup();
            return Err(AppError::msg("Không có xe ra đang chờ trên làn này"));
        }
        None => return Err(AppError::msg("Không có xe ra đang chờ trên làn này")),
    };
    audit::log(
        &state.db(),
        Some(&sess_id),
        Some(&op.id),
        "refuse_exit",
        Some(serde_json::json!({ "card_id": card_id, "fee": fee })),
    )
}
