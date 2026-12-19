use crate::db::repo;
use crate::domain::audit;
use crate::error::{AppError, Result};
use chrono::{Duration, NaiveDateTime, NaiveTime};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const CONFIG_KEY: &str = "pricing";

/// Một mốc: gửi dưới `up_to_minutes` phút thì thu `price`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tier {
    pub up_to_minutes: i64,
    pub price: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VehiclePrice {
    pub tiers: Vec<Tier>,
    pub night_price: i64,
}

/// Bảng giá khách vãng lai, lưu JSON trong app_config["pricing"].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pricing {
    /// "HH:MM" — khung đêm, giờ gửi trong khung này đã nằm trong giá qua đêm.
    pub night_from: String,
    pub night_to: String,
    pub vehicles: BTreeMap<String, VehiclePrice>,
}

impl Default for Pricing {
    fn default() -> Self {
        let price = |k: i64| VehiclePrice {
            tiers: vec![
                Tier { up_to_minutes: 60, price: 3000 * k },
                Tier { up_to_minutes: 240, price: 5000 * k },
                Tier { up_to_minutes: 480, price: 10000 * k },
            ],
            night_price: 10000 * k,
        };
        Pricing {
            night_from: "18:00".into(),
            night_to: "06:00".into(),
            vehicles: [("motorbike", price(1)), ("car", price(10)), ("truck", price(10))]
                .into_iter()
                .map(|(v, p)| (v.to_string(), p))
                .collect(),
        }
    }
}

fn hm(s: &str) -> Result<NaiveTime> {
    NaiveTime::parse_from_str(s, "%H:%M").map_err(|_| AppError::msg(format!("Giờ không hợp lệ: {s}")))
}

impl Pricing {
    fn validate(&self) -> Result<()> {
        hm(&self.night_from)?;
        hm(&self.night_to)?;
        for v in crate::domain::session::VEHICLE_TYPES {
            let p = self.vehicles.get(v).ok_or_else(|| AppError::msg(format!("Thiếu bảng giá cho: {v}")))?;
            if p.tiers.is_empty() {
                return Err(AppError::msg("Mỗi loại xe cần ít nhất 1 mốc giá"));
            }
            let mut last = 0;
            for t in &p.tiers {
                if t.up_to_minutes <= last {
                    return Err(AppError::msg("Các mốc thời gian phải tăng dần"));
                }
                if t.price < 0 {
                    return Err(AppError::msg("Giá không được âm"));
                }
                last = t.up_to_minutes;
            }
            if p.night_price < 0 {
                return Err(AppError::msg("Giá không được âm"));
            }
        }
        Ok(())
    }

    /// Phí khách vãng lai:
    /// - Mỗi lần xe còn trong bãi lúc 0h cộng 1 lần giá qua đêm.
    /// - Phần giờ còn lại tính theo mốc (nếu qua đêm: chỉ tính giờ ngoài khung đêm);
    ///   quá mốc cuối thì cộng lại từ đầu bảng.
    pub fn calc(&self, vehicle: &str, entry: NaiveDateTime, exit: NaiveDateTime) -> Result<i64> {
        let p = self
            .vehicles
            .get(vehicle)
            .ok_or_else(|| AppError::msg(format!("Chưa cấu hình bảng giá cho loại xe: {vehicle}")))?;
        let total = (exit - entry).num_seconds().max(0);
        let nights = (exit.date() - entry.date()).num_days().max(0);
        let day_secs = if nights == 0 { total } else { total - self.night_overlap(entry, exit)? };
        let minutes = (day_secs + 59) / 60;
        let minutes = if nights == 0 { minutes.max(1) } else { minutes };
        Ok(nights * p.night_price + tier_fee(&p.tiers, minutes))
    }

    /// Số giây của [entry, exit] rơi vào các khung đêm.
    fn night_overlap(&self, entry: NaiveDateTime, exit: NaiveDateTime) -> Result<i64> {
        let (from, to) = (hm(&self.night_from)?, hm(&self.night_to)?);
        let mut sum = 0;
        let mut d = entry.date() - Duration::days(1);
        while d <= exit.date() {
            let start = d.and_time(from);
            let end = if to <= from { (d + Duration::days(1)).and_time(to) } else { d.and_time(to) };
            sum += (exit.min(end) - entry.max(start)).num_seconds().max(0);
            d += Duration::days(1);
        }
        Ok(sum)
    }
}

fn tier_fee(tiers: &[Tier], minutes: i64) -> i64 {
    let last = tiers.last().expect("đã validate: có ít nhất 1 mốc");
    let rem = minutes % last.up_to_minutes;
    let rem_fee = if rem == 0 { 0 } else { tiers.iter().find(|t| rem < t.up_to_minutes).map_or(0, |t| t.price) };
    minutes / last.up_to_minutes * last.price + rem_fee
}

pub fn get_pricing(conn: &Connection) -> Result<Pricing> {
    match repo::get_config(conn, CONFIG_KEY)? {
        Some(json) => serde_json::from_str(&json).map_err(|e| AppError::msg(format!("Bảng giá hỏng: {e}"))),
        None => Ok(Pricing::default()),
    }
}

pub fn save_pricing(conn: &mut Connection, actor: &str, pricing: &Pricing) -> Result<()> {
    pricing.validate()?;
    let json = serde_json::to_string(pricing).map_err(|e| AppError::msg(e.to_string()))?;
    let tx = conn.transaction()?;
    repo::set_config(&tx, CONFIG_KEY, &json)?;
    audit::log(&tx, None, Some(actor), "pricing_update", Some(serde_json::to_value(pricing).unwrap()))?;
    tx.commit()?;
    Ok(())
}

/// Vé tháng còn hạn (hoặc không giới hạn) miễn phí. VIP chỉ là vé tháng có ghi chú "VIP".
pub fn is_free(card_type: &str, valid_to: Option<NaiveDateTime>, at: NaiveDateTime) -> bool {
    match card_type {
        "monthly" => valid_to.map_or(true, |v| v >= at),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::parse;

    fn fee(vehicle: &str, a: &str, b: &str) -> i64 {
        Pricing::default().calc(vehicle, parse(a).unwrap(), parse(b).unwrap()).unwrap()
    }

    #[test]
    fn daytime_tiers() {
        assert_eq!(fee("motorbike", "2026-11-25 08:00:00", "2026-11-25 08:00:00"), 3000); // tối thiểu 1 phút
        assert_eq!(fee("motorbike", "2026-11-25 08:00:00", "2026-11-25 08:59:00"), 3000);
        assert_eq!(fee("motorbike", "2026-11-25 08:00:00", "2026-11-25 09:00:00"), 5000);
        assert_eq!(fee("motorbike", "2026-11-25 08:00:00", "2026-11-25 12:00:00"), 10000);
        assert_eq!(fee("motorbike", "2026-11-25 08:00:00", "2026-11-25 16:00:00"), 10000);
        // quá 8 tiếng: cộng thêm theo mốc
        assert_eq!(fee("motorbike", "2026-11-25 06:00:00", "2026-11-25 17:00:00"), 15000);
        // buổi tối không qua 0h vẫn tính theo giờ
        assert_eq!(fee("motorbike", "2026-11-25 19:00:00", "2026-11-25 21:00:00"), 5000);
        assert_eq!(fee("car", "2026-11-25 08:00:00", "2026-11-25 08:30:00"), 30000);
    }

    #[test]
    fn overnight() {
        // trọn trong khung đêm
        assert_eq!(fee("motorbike", "2026-11-25 20:00:00", "2026-11-26 05:00:00"), 10000);
        // vào 17h, ra 7h: đêm + 2 tiếng ngoài khung đêm
        assert_eq!(fee("motorbike", "2026-11-25 17:00:00", "2026-11-26 07:00:00"), 15000);
        // 2 đêm + 12 tiếng ban ngày (8h + 4h)
        assert_eq!(fee("motorbike", "2026-11-25 20:00:00", "2026-11-27 05:00:00"), 40000);
        assert_eq!(fee("car", "2026-11-25 20:00:00", "2026-11-26 05:00:00"), 100000);
    }

    #[test]
    fn validate_rejects_bad_tables() {
        let mut p = Pricing::default();
        p.validate().unwrap();
        p.vehicles.get_mut("car").unwrap().tiers[1].up_to_minutes = 30;
        assert!(p.validate().is_err());
        let mut p = Pricing::default();
        p.vehicles.remove("truck");
        assert!(p.validate().is_err());
        let mut p = Pricing::default();
        p.night_from = "25:00".into();
        assert!(p.validate().is_err());
    }

    #[test]
    fn free_rules() {
        let now = parse("2026-11-25 10:00:00").unwrap();
        assert!(is_free("monthly", None, now));
        assert!(is_free("monthly", parse("2026-12-01"), now));
        assert!(!is_free("monthly", parse("2026-11-01"), now));
        assert!(!is_free("guest", None, now));
    }
}
