use crate::domain::audit;
use crate::error::{AppError, Result};
use crate::util;
use rusqlite::{params, Connection};

/// Khóa / mở khóa thẻ. Thẻ bị khóa không vào bãi được (kể cả thẻ HĐ).
/// Xe đang trong bãi vẫn ra được để không bị kẹt xe; chỉ chặn lượt vào sau.
pub fn set_card_blocked(conn: &mut Connection, actor_id: &str, card_id: &str, blocked: bool) -> Result<()> {
    let (from, to) = if blocked { ("active", "blocked") } else { ("blocked", "active") };
    let tx = conn.transaction()?;
    let n = tx.execute(
        "UPDATE cards SET status = ?1, updated_at = ?2 WHERE id = ?3 AND status = ?4",
        params![to, util::fmt(util::now()), card_id, from],
    )?;
    if n == 0 {
        return Err(AppError::msg(if blocked { "Thẻ không ở trạng thái hoạt động" } else { "Thẻ không bị khóa" }));
    }
    let action = if blocked { "card_block" } else { "card_unblock" };
    audit::log(&tx, None, Some(actor_id), action, Some(serde_json::json!({ "card_id": card_id })))?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use crate::domain::{auth, customers, session};

    #[test]
    fn blocked_contract_card_cannot_enter_until_unblocked() {
        let mut conn = open_memory();
        let op = auth::create_first_manager(&mut conn, "admin", "matkhau123", "Admin").unwrap().id;
        conn.execute("INSERT INTO cards (id, card_type, display_code) VALUES ('C1', 'guest', 'C1')", []).unwrap();
        let input = customers::CustomerInput {
            name: "Khách A".into(),
            phone: None,
            address: None,
            contract_to: None,
            notes: None,
        };
        let cu = customers::save_customer(&mut conn, &op, None, &input).unwrap();
        customers::assign_card(&mut conn, &op, &cu, "C1", None, "car").unwrap();
        let now = util::now();

        set_card_blocked(&mut conn, &op, "C1", true).unwrap();
        assert!(set_card_blocked(&mut conn, &op, "C1", true).is_err()); // đã khóa rồi
        let err = session::validate_entry(&conn, "C1", now).unwrap_err().to_string();
        assert!(err.contains("bị khóa"), "{err}");

        set_card_blocked(&mut conn, &op, "C1", false).unwrap();
        session::validate_entry(&conn, "C1", now).unwrap();
        assert!(set_card_blocked(&mut conn, &op, "khongco", true).is_err());
    }
}
