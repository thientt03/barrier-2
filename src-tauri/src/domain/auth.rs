use crate::domain::audit;
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

const BCRYPT_COST: u32 = 12;
const MIN_PASSWORD_LEN: usize = 8;

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct Operator {
    pub id: String,
    pub username: String,
    pub full_name: String,
    pub role: String,
}

pub fn has_any_operator(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row("SELECT EXISTS(SELECT 1 FROM operators)", [], |r| r.get(0))?)
}

/// Nhân viên kèm trạng thái, cho màn quản lý nhân viên.
#[derive(Debug, Clone, Serialize)]
pub struct OperatorRow {
    #[serde(flatten)]
    pub op: Operator,
    pub is_active: bool,
}

fn hash_password(password: &str) -> Result<String> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::msg(format!("Mật khẩu tối thiểu {MIN_PASSWORD_LEN} ký tự")));
    }
    bcrypt::hash(password, BCRYPT_COST).map_err(|e| AppError::Other(e.to_string()))
}

/// Kiểm tra dữ liệu + băm mật khẩu (chậm) trước khi mở transaction.
fn new_operator(username: &str, password: &str, full_name: &str, role: &str) -> Result<(Operator, String)> {
    let username = username.trim();
    let full_name = full_name.trim();
    if username.is_empty() || full_name.is_empty() {
        return Err(AppError::msg("Vui lòng nhập tên đăng nhập và họ tên"));
    }
    if !["staff", "manager"].contains(&role) {
        return Err(AppError::msg("Vai trò không hợp lệ"));
    }
    let hash = hash_password(password)?;
    let op = Operator {
        id: uuid::Uuid::new_v4().to_string(),
        username: username.into(),
        full_name: full_name.into(),
        role: role.into(),
    };
    Ok((op, hash))
}

fn insert_operator(conn: &Connection, op: &Operator, hash: &str) -> Result<()> {
    let taken: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM operators WHERE username = ?1)",
        params![op.username],
        |r| r.get(0),
    )?;
    if taken {
        return Err(AppError::msg("Tên đăng nhập đã tồn tại"));
    }
    conn.execute(
        "INSERT INTO operators (id, username, password_hash, full_name, role) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![op.id, op.username, hash, op.full_name, op.role],
    )?;
    Ok(())
}

/// Tạo manager đầu tiên. Chỉ thành công khi chưa có operator nào.
pub fn create_first_manager(
    conn: &mut Connection,
    username: &str,
    password: &str,
    full_name: &str,
) -> Result<Operator> {
    let (op, hash) = new_operator(username, password, full_name, "manager")?;
    let tx = conn.transaction()?;
    if has_any_operator(&tx)? {
        return Err(AppError::msg("Hệ thống đã được thiết lập"));
    }
    insert_operator(&tx, &op, &hash)?;
    audit::log(&tx, None, Some(&op.id), "setup", Some(serde_json::json!({ "username": op.username })))?;
    tx.commit()?;
    Ok(op)
}

pub fn list_operators(conn: &Connection) -> Result<Vec<OperatorRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, username, full_name, role, is_active FROM operators ORDER BY is_active DESC, role, full_name",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(OperatorRow {
            op: Operator { id: r.get(0)?, username: r.get(1)?, full_name: r.get(2)?, role: r.get(3)? },
            is_active: r.get::<_, Option<i64>>(4)?.unwrap_or(1) == 1,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Manager tạo nhân viên mới (bảo vệ hoặc quản lý).
pub fn create_operator(
    conn: &mut Connection,
    actor_id: &str,
    username: &str,
    password: &str,
    full_name: &str,
    role: &str,
) -> Result<Operator> {
    let (op, hash) = new_operator(username, password, full_name, role)?;
    let tx = conn.transaction()?;
    insert_operator(&tx, &op, &hash)?;
    audit::log(
        &tx,
        None,
        Some(actor_id),
        "operator_create",
        Some(serde_json::json!({ "operator_id": op.id, "username": op.username, "role": op.role })),
    )?;
    tx.commit()?;
    Ok(op)
}

fn update_operator(conn: &mut Connection, actor_id: &str, target_id: &str, sql: &str, value: &dyn rusqlite::ToSql, action: &str) -> Result<()> {
    let tx = conn.transaction()?;
    if tx.execute(sql, params![value, target_id])? == 0 {
        return Err(AppError::msg("Không tìm thấy nhân viên"));
    }
    audit::log(&tx, None, Some(actor_id), action, Some(serde_json::json!({ "operator_id": target_id })))?;
    tx.commit()?;
    Ok(())
}

/// Khóa / mở khóa tài khoản. Không xóa để audit log vẫn trỏ đúng người.
pub fn set_operator_active(conn: &mut Connection, actor_id: &str, target_id: &str, active: bool) -> Result<()> {
    if actor_id == target_id {
        return Err(AppError::msg("Không thể tự khóa tài khoản của chính mình"));
    }
    let action = if active { "operator_unlock" } else { "operator_lock" };
    update_operator(conn, actor_id, target_id, "UPDATE operators SET is_active = ?1 WHERE id = ?2", &(active as i64), action)
}

/// Xóa hẳn tài khoản. Chỉ được khi tài khoản chưa có lịch sử (đăng nhập, xe vào/ra...),
/// vì audit log và phiên đỗ xe phải luôn trỏ được về người thao tác. Có lịch sử -> dùng Khóa.
pub fn delete_operator(conn: &mut Connection, actor_id: &str, target_id: &str) -> Result<()> {
    if actor_id == target_id {
        return Err(AppError::msg("Không thể tự xóa tài khoản của chính mình"));
    }
    let tx = conn.transaction()?;
    let has_history: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM audit_logs WHERE operator_id = ?1) \
         OR EXISTS(SELECT 1 FROM sessions WHERE entry_operator = ?1 OR exit_operator = ?1)",
        params![target_id],
        |r| r.get(0),
    )?;
    if has_history {
        return Err(AppError::msg("Nhân viên đã có lịch sử thao tác nên không xóa được — hãy dùng Khóa"));
    }
    let username: Option<String> = tx
        .query_row("SELECT username FROM operators WHERE id = ?1", params![target_id], |r| r.get(0))
        .optional()?;
    let username = username.ok_or_else(|| AppError::msg("Không tìm thấy nhân viên"))?;
    tx.execute("DELETE FROM operators WHERE id = ?1", params![target_id])?;
    audit::log(
        &tx,
        None,
        Some(actor_id),
        "operator_delete",
        Some(serde_json::json!({ "operator_id": target_id, "username": username })),
    )?;
    tx.commit()?;
    Ok(())
}

pub fn reset_password(conn: &mut Connection, actor_id: &str, target_id: &str, password: &str) -> Result<()> {
    let hash = hash_password(password)?;
    update_operator(conn, actor_id, target_id, "UPDATE operators SET password_hash = ?1 WHERE id = ?2", &hash, "operator_reset_password")
}

/// Xác thực. Ghi audit `login` / `login_failed`. Thông báo lỗi không tiết lộ tên đăng nhập có tồn tại hay không.
pub fn verify_login(conn: &Connection, username: &str, password: &str) -> Result<Operator> {
    let username = username.trim();
    let row: Option<(Operator, String)> = conn
        .query_row(
            "SELECT id, username, full_name, role, password_hash FROM operators \
             WHERE username = ?1 AND is_active = 1",
            params![username],
            |r| {
                Ok((
                    Operator { id: r.get(0)?, username: r.get(1)?, full_name: r.get(2)?, role: r.get(3)? },
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?;

    // Luôn tốn một lần bcrypt (kể cả khi user không tồn tại) để thời gian phản hồi không lộ thông tin.
    let ok = match &row {
        Some((_, hash)) => bcrypt::verify(password, hash).unwrap_or(false),
        None => {
            let _ = bcrypt::hash(password, BCRYPT_COST);
            false
        }
    };

    match row {
        Some((op, _)) if ok => {
            audit::log(conn, None, Some(&op.id), "login", None)?;
            Ok(op)
        }
        _ => {
            audit::log(
                conn,
                None,
                None,
                "login_failed",
                Some(serde_json::json!({ "username": username })),
            )?;
            Err(AppError::msg("Sai tên đăng nhập hoặc mật khẩu"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;

    #[test]
    fn setup_then_login() {
        let mut conn = open_memory();
        assert!(!has_any_operator(&conn).unwrap());
        create_first_manager(&mut conn, "admin", "matkhau123", "Quản lý").unwrap();
        assert!(has_any_operator(&conn).unwrap());

        assert_eq!(verify_login(&conn, "admin", "matkhau123").unwrap().role, "manager");
        assert!(verify_login(&conn, "admin", "sai").is_err());
        assert!(verify_login(&conn, "khongco", "matkhau123").is_err());

        let failed: i64 = conn
            .query_row("SELECT COUNT(*) FROM audit_logs WHERE action='login_failed'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(failed, 2);
    }

    #[test]
    fn setup_only_once_and_rejects_short_password() {
        let mut conn = open_memory();
        assert!(create_first_manager(&mut conn, "admin", "ngan", "A").is_err());
        create_first_manager(&mut conn, "admin", "matkhau123", "A").unwrap();
        assert!(create_first_manager(&mut conn, "admin2", "matkhau123", "B").is_err());
    }

    #[test]
    fn manage_operators() {
        let mut conn = open_memory();
        let boss = create_first_manager(&mut conn, "admin", "matkhau123", "Quản lý").unwrap();
        let bv = create_operator(&mut conn, &boss.id, " bv1 ", "baove1234", "Bảo vệ 1", "staff").unwrap();
        assert_eq!(bv.username, "bv1");
        assert!(create_operator(&mut conn, &boss.id, "bv1", "baove1234", "Trùng", "staff").is_err());
        assert!(create_operator(&mut conn, &boss.id, "bv2", "baove1234", "X", "admin").is_err());
        assert!(create_operator(&mut conn, &boss.id, "bv2", "ngan", "X", "staff").is_err());
        assert_eq!(verify_login(&conn, "bv1", "baove1234").unwrap().role, "staff");

        // Khóa -> không đăng nhập được; mở lại -> được. Không tự khóa mình.
        set_operator_active(&mut conn, &boss.id, &bv.id, false).unwrap();
        assert!(verify_login(&conn, "bv1", "baove1234").is_err());
        assert!(!list_operators(&conn).unwrap().iter().find(|o| o.op.id == bv.id).unwrap().is_active);
        set_operator_active(&mut conn, &boss.id, &bv.id, true).unwrap();
        assert!(verify_login(&conn, "bv1", "baove1234").is_ok());
        assert!(set_operator_active(&mut conn, &boss.id, &boss.id, false).is_err());
        assert!(set_operator_active(&mut conn, &boss.id, "khongco", false).is_err());

        reset_password(&mut conn, &boss.id, &bv.id, "matkhaumoi1").unwrap();
        assert!(verify_login(&conn, "bv1", "baove1234").is_err());
        assert!(verify_login(&conn, "bv1", "matkhaumoi1").is_ok());

        let logged: i64 = conn
            .query_row("SELECT COUNT(*) FROM audit_logs WHERE action LIKE 'operator_%'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(logged, 4);

        // bv1 đã đăng nhập (có lịch sử) -> không xóa được; tài khoản tạo nhầm chưa dùng -> xóa được.
        assert!(delete_operator(&mut conn, &boss.id, &bv.id).is_err());
        assert!(delete_operator(&mut conn, &boss.id, &boss.id).is_err());
        let nham = create_operator(&mut conn, &boss.id, "nham", "matkhau123", "Tạo nhầm", "staff").unwrap();
        delete_operator(&mut conn, &boss.id, &nham.id).unwrap();
        assert!(list_operators(&conn).unwrap().iter().all(|o| o.op.id != nham.id));
        assert!(delete_operator(&mut conn, &boss.id, &nham.id).is_err());
    }
}
