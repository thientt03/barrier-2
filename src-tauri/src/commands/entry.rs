use super::check_lane;
use crate::domain::session;
use crate::db::repo::Card;
use crate::error::{AppError, Result};
use crate::state::{data_url, AppState, Pending};
use crate::util;
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
pub struct EntryPreview {
    pub lane: String,
    pub card: Card,
    pub entry_time: String,
    pub photo: String,
    pub driver_photo: String,
    /// Biển số đọc tự động từ ảnh (OCR); None nếu không đọc được.
    pub plate_text: Option<String>,
}

/// Bước 1: quẹt thẻ -> kiểm tra + chụp ảnh. CHƯA ghi DB; chờ bảo vệ xác nhận.
// async: chụp camera thật mất tới vài giây, không được chặn luồng giao diện.
#[tauri::command(async)]
pub fn prepare_entry(state: State<'_, AppState>, card_code: String, lane: String) -> Result<EntryPreview> {
    state.require_user()?;
    check_lane(&lane, "entry")?;

    let at = util::now();
    let card = session::validate_entry(&state.db(), &card_code, at)?;

    let (temps, [plate, driver]) = state.capture_pair(&lane)?;
    state.set_pending(&lane, Pending::Entry { card: card.clone(), temps, at });

    Ok(EntryPreview {
        lane,
        card,
        entry_time: util::fmt(at),
        photo: data_url(&plate),
        driver_photo: data_url(&driver),
        plate_text: crate::ocr::read_plate(&plate),
    })
}

/// Chụp lại ảnh cho thao tác đang chờ (F5). Trả về [ảnh biển số, ảnh người lái, biển số đọc được].
#[tauri::command(async)]
pub fn recapture(state: State<'_, AppState>, lane: String) -> Result<(String, String, Option<String>)> {
    state.require_user()?;
    let [plate, driver] = state.recapture(&lane)?;
    Ok((data_url(&plate), data_url(&driver), crate::ocr::read_plate(&plate)))
}

/// Bỏ thao tác đang chờ (Esc).
#[tauri::command]
pub fn cancel_pending(state: State<'_, AppState>, lane: String) -> Result<()> {
    state.require_user()?;
    state.discard_pending(&lane);
    Ok(())
}

/// Bước 2: bảo vệ xác nhận (kèm biển số nhập tay có thể trống, loại xe nếu là khách vãng lai)
/// -> tạo phiên đỗ xe. Trả về session_id.
/// Phần mềm KHÔNG điều khiển barrier; bảo vệ tự bấm nút vật lý.
#[tauri::command]
pub fn confirm_entry(
    state: State<'_, AppState>,
    lane: String,
    plate: Option<String>,
    vehicle_type: Option<String>,
) -> Result<String> {
    let op = state.require_user()?;
    let (card, temps, at) = match state.take_pending(&lane) {
        Some(Pending::Entry { card, temps, at }) => (card, temps, at),
        Some(other) => {
            other.cleanup();
            return Err(AppError::msg("Không có xe vào đang chờ xác nhận trên làn này"));
        }
        None => return Err(AppError::msg("Không có xe vào đang chờ xác nhận trên làn này")),
    };

    let session_id = uuid::Uuid::new_v4().to_string();
    let rels = match state.keep_photos(&temps, at, "entry", &session_id) {
        Ok(r) => r,
        Err(e) => {
            for t in &temps {
                let _ = std::fs::remove_file(t);
            }
            return Err(e);
        }
    };
    let res = session::create_session(
        &mut state.db(),
        &session_id,
        &card.id,
        &lane,
        at,
        &rels,
        plate.as_deref(),
        vehicle_type.as_deref(),
        &op.id,
    );
    if let Err(e) = res {
        state.remove_photos(&rels);
        return Err(e);
    }
    Ok(session_id)
}
