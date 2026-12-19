use crate::db::repo::{self, Card, CARD_SELECT};
use crate::domain::{audit, session};
use crate::error::{AppError, Result};
use crate::util;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct Customer {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub contract_to: Option<String>,
    pub notes: Option<String>,
    pub cards: Vec<Card>,
}

#[derive(Debug, Deserialize)]
pub struct CustomerInput {
    pub name: String,
    pub phone: Option<String>,
    pub address: Option<String>,
    /// "YYYY-MM-DD" (hết ngày đó). Trống = không thời hạn.
    pub contract_to: Option<String>,
    pub notes: Option<String>,
}

fn clean(s: &Option<String>) -> Option<String> {
    s.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(String::from)
}

pub fn list_customers(conn: &Connection) -> Result<Vec<Customer>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, phone, address, contract_to, notes FROM customers ORDER BY name COLLATE NOCASE",
    )?;
    let mut customers = stmt
        .query_map([], |r| {
            Ok(Customer {
                id: r.get(0)?,
                name: r.get(1)?,
                phone: r.get(2)?,
                address: r.get(3)?,
                contract_to: r.get(4)?,
                notes: r.get(5)?,
                cards: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut cards = conn.prepare(&format!("{CARD_SELECT} WHERE c.customer_id = ?1 ORDER BY c.display_code"))?;
    for c in &mut customers {
        c.cards = cards.query_map(params![c.id], Card::from_row)?.collect::<rusqlite::Result<_>>()?;
    }
    Ok(customers)
}

/// Tạo (id = None) hoặc sửa khách. Trả về id. Gia hạn hợp đồng = sửa `contract_to`.
pub fn save_customer(conn: &mut Connection, actor_id: &str, id: Option<&str>, input: &CustomerInput) -> Result<String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::msg("Vui lòng nhập tên khách"));
    }
    let contract_to = match clean(&input.contract_to) {
        Some(s) => Some(util::parse(&s).map(util::fmt).ok_or_else(|| AppError::msg("Hạn hợp đồng không hợp lệ"))?),
        None => None,
    };
    let (phone, address, notes) = (clean(&input.phone), clean(&input.address), clean(&input.notes));

    let tx = conn.transaction()?;
    let id = match id {
        Some(id) => {
            let n = tx.execute(
                "UPDATE customers SET name=?1, phone=?2, address=?3, contract_to=?4, notes=?5 WHERE id=?6",
                params![name, phone, address, contract_to, notes, id],
            )?;
            if n == 0 {
                return Err(AppError::msg("Không tìm thấy khách"));
            }
            id.to_string()
        }
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO customers (id, name, phone, address, contract_to, notes) VALUES (?1,?2,?3,?4,?5,?6)",
                params![id, name, phone, address, contract_to, notes],
            )?;
            id
        }
    };
    audit::log(
        &tx,
        None,
        Some(actor_id),
        "customer_save",
        Some(serde_json::json!({ "customer_id": id, "name": name, "contract_to": contract_to })),
    )?;
    tx.commit()?;
    Ok(id)
}

/// Đổi loại thẻ giữa chừng làm sai cách tính phí của lượt đang gửi -> chặn.
fn ensure_not_parked(conn: &Connection, card_id: &str) -> Result<()> {
    if repo::find_active_session(conn, card_id)?.is_some() {
        return Err(AppError::msg("Thẻ đang trong bãi — cho xe ra trước rồi mới đổi"));
    }
    Ok(())
}

/// Gắn một thẻ (đang là thẻ khách vãng lai) cho khách hợp đồng, kèm biển số + loại xe.
pub fn assign_card(
    conn: &mut Connection,
    actor_id: &str,
    customer_id: &str,
    card_code: &str,
    plate: Option<&str>,
    vehicle_type: &str,
) -> Result<()> {
    if !session::VEHICLE_TYPES.contains(&vehicle_type) {
        return Err(AppError::msg("Chọn loại xe"));
    }
    let tx = conn.transaction()?;
    let exists: Option<i64> =
        tx.query_row("SELECT 1 FROM customers WHERE id = ?1", params![customer_id], |r| r.get(0)).optional()?;
    if exists.is_none() {
        return Err(AppError::msg("Không tìm thấy khách"));
    }
    let card = repo::find_card(&tx, card_code)?.ok_or_else(|| AppError::msg("Không tìm thấy thẻ"))?;
    if card.customer_id.is_some() {
        return Err(AppError::msg("Thẻ đã gắn cho khách khác — gỡ ra trước"));
    }
    if card.status != "active" {
        return Err(AppError::msg("Thẻ không ở trạng thái hoạt động"));
    }
    ensure_not_parked(&tx, &card.id)?;
    let plate = session::normalize_plate(plate);
    tx.execute(
        "UPDATE cards SET customer_id=?1, card_type='monthly', vehicle_plate=?2, vehicle_type=?3, updated_at=?4 WHERE id=?5",
        params![customer_id, plate, vehicle_type, util::fmt(util::now()), card.id],
    )?;
    audit::log(
        &tx,
        None,
        Some(actor_id),
        "card_assign",
        Some(serde_json::json!({ "card_id": card.id, "customer_id": customer_id, "plate": plate, "vehicle_type": vehicle_type })),
    )?;
    tx.commit()?;
    Ok(())
}

/// Gỡ thẻ khỏi khách -> thẻ trở lại thành thẻ khách vãng lai trắng.
pub fn unassign_card(conn: &mut Connection, actor_id: &str, card_id: &str) -> Result<()> {
    let tx = conn.transaction()?;
    ensure_not_parked(&tx, card_id)?;
    let n = tx.execute(
        "UPDATE cards SET customer_id=NULL, card_type='guest', vehicle_plate=NULL, vehicle_type=NULL, \
         valid_to=NULL, owner_name=NULL, owner_phone=NULL, updated_at=?1 WHERE id=?2",
        params![util::fmt(util::now()), card_id],
    )?;
    if n == 0 {
        return Err(AppError::msg("Không tìm thấy thẻ"));
    }
    audit::log(&tx, None, Some(actor_id), "card_unassign", Some(serde_json::json!({ "card_id": card_id })))?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use crate::domain::{auth, session};

    fn input(name: &str, contract_to: Option<&str>) -> CustomerInput {
        CustomerInput {
            name: name.into(),
            phone: Some(" 0901 ".into()),
            address: Some("A-1203".into()),
            contract_to: contract_to.map(Into::into),
            notes: None,
        }
    }

    #[test]
    fn contract_customer_flow() {
        let mut conn = open_memory();
        let op = auth::create_first_manager(&mut conn, "admin", "matkhau123", "Admin").unwrap().id;
        for id in ["CARD01", "CARD02"] {
            conn.execute("INSERT INTO cards (id, card_type, display_code) VALUES (?1, 'guest', ?1)", params![id]).unwrap();
        }
        assert!(save_customer(&mut conn, &op, None, &input("  ", None)).is_err());
        let cu = save_customer(&mut conn, &op, None, &input("Nguyễn Văn A", Some("2026-12-31"))).unwrap();

        // Gắn 2 thẻ cho cùng 1 khách -> thẻ thành HĐ, mang thông tin + hạn của khách.
        assert!(assign_card(&mut conn, &op, &cu, "CARD01", None, "plane").is_err());
        assign_card(&mut conn, &op, &cu, "card01", Some("29a 12345"), "car").unwrap();
        assign_card(&mut conn, &op, &cu, "CARD02", None, "motorbike").unwrap();
        assert!(assign_card(&mut conn, &op, &cu, "CARD01", None, "car").is_err()); // đã gắn
        let card = repo::find_card(&conn, "CARD01").unwrap().unwrap();
        assert_eq!(card.card_type, "monthly");
        assert_eq!(card.owner_name.as_deref(), Some("Nguyễn Văn A"));
        assert_eq!(card.owner_phone.as_deref(), Some("0901"));
        assert_eq!(card.owner_address.as_deref(), Some("A-1203"));
        assert_eq!(card.vehicle_plate.as_deref(), Some("29A 12345"));
        assert_eq!(card.valid_to.as_deref(), Some("2026-12-31 23:59:59"));
        assert_eq!(list_customers(&conn).unwrap()[0].cards.len(), 2);

        // Hết hạn -> không vào được; gia hạn 1 lần -> mọi thẻ của khách vào lại được.
        let jan = util::parse("2027-01-05 08:00:00").unwrap();
        assert!(session::validate_entry(&conn, "CARD01", jan).is_err());
        assert!(session::validate_entry(&conn, "CARD02", jan).is_err());
        save_customer(&mut conn, &op, Some(&cu), &input("Nguyễn Văn A", Some("2027-06-30"))).unwrap();
        session::validate_entry(&conn, "CARD01", jan).unwrap();
        session::validate_entry(&conn, "CARD02", jan).unwrap();

        // Thẻ đang trong bãi -> không gỡ được; ra rồi gỡ -> thành thẻ vãng lai trắng.
        let photos = ["a".to_string(), "b".to_string()];
        session::create_session(&mut conn, "s1", "CARD01", "entry", jan, &photos, None, None, &op).unwrap();
        assert!(unassign_card(&mut conn, &op, "CARD01").is_err());
        conn.execute("UPDATE sessions SET status='completed' WHERE id='s1'", []).unwrap();
        unassign_card(&mut conn, &op, "CARD01").unwrap();
        let card = repo::find_card(&conn, "CARD01").unwrap().unwrap();
        assert_eq!((card.card_type.as_str(), card.customer_id, card.owner_name), ("guest", None, None));
    }
}
