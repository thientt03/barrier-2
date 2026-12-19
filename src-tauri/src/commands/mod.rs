pub mod activation;
pub mod auth;
pub mod camera;
pub mod cards;
pub mod customers;
pub mod entry;
pub mod exit;
pub mod machine;
pub mod operators;
pub mod pricing;
pub mod reader;

use crate::error::{AppError, Result};

/// Tối đa 2 làn vào + 2 làn ra. Máy nào chạy làn nào do cấu hình máy (machine.rs) quyết định.
pub const LANES: [&str; 4] = ["entry1", "entry2", "exit1", "exit2"];

/// `expected` = "entry" hoặc "exit".
pub(crate) fn check_lane(lane: &str, expected: &str) -> Result<()> {
    if LANES.contains(&lane) && lane.starts_with(expected) { Ok(()) } else { Err(AppError::msg("Làn không hợp lệ")) }
}
