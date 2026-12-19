use crate::domain::auth::Operator;
use crate::activation;
use crate::db::{self, repo, repo::ActiveSession, repo::Card};
use crate::error::{AppError, Result};
use crate::hardware::serial_reader::ReaderHandle;
use crate::hardware::{dahua::DahuaCamera, Camera, MockCamera};
use base64::Engine;
use chrono::NaiveDateTime;
use rusqlite::Connection;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Một ca trực kéo dài tối đa 8 giờ (spec 12.2).
const SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);

/// Ảnh tạm của 2 camera mỗi làn: [camera biển số, camera người lái].
pub type Temps = [PathBuf; 2];

/// Thao tác đang chờ bảo vệ xác nhận, theo từng làn. Chưa ghi vào DB.
pub enum Pending {
    Entry {
        card: Card,
        temps: Temps,
        at: NaiveDateTime,
    },
    Exit {
        card: Card,
        session: ActiveSession,
        temps: Temps,
        at: NaiveDateTime,
        duration: i64,
        fee: i64,
    },
}

impl Pending {
    pub fn temps(&self) -> &Temps {
        match self {
            Pending::Entry { temps, .. } | Pending::Exit { temps, .. } => temps,
        }
    }

    /// Xóa ảnh tạm khi thao tác bị hủy.
    pub fn cleanup(&self) {
        for t in self.temps() {
            let _ = std::fs::remove_file(t);
        }
    }
}

thread_local! {
    /// Phiên đăng nhập của luồng hiện tại: "local" = giao diện trên chính máy này;
    /// luồng máy chủ LAN đặt mã phiên của máy con gửi lệnh tới (xem lan.rs).
    static SESSION: RefCell<String> = RefCell::new("local".into());
}

/// Chạy `f` dưới phiên đăng nhập `key` (dùng cho lệnh từ máy con).
pub fn with_session<R>(key: &str, f: impl FnOnce() -> R) -> R {
    SESSION.with(|s| *s.borrow_mut() = format!("remote:{key}"));
    let r = f();
    SESSION.with(|s| *s.borrow_mut() = "local".into());
    r
}

fn session_key() -> String {
    SESSION.with(|s| s.borrow().clone())
}

pub struct AppState {
    db: Mutex<Connection>,
    pub data_dir: PathBuf,
    /// Người đăng nhập theo phiên (mỗi máy con 1 phiên, máy này là "local").
    users: Mutex<HashMap<String, (Operator, Instant)>>,
    /// Mã phiên máy này gửi kèm khi là máy con.
    pub client_session: String,
    pending: Mutex<HashMap<String, Pending>>,
    readers: Mutex<HashMap<String, ReaderHandle>>,
    /// Trạng thái đầu đọc serial theo hướng; không có = hướng đó không cấu hình cổng serial.
    reader_status: Mutex<HashMap<String, bool>>,
    /// Mã máy, hoặc lỗi nếu không đọc được ID hệ điều hành.
    pub machine_code: std::result::Result<String, String>,
    /// Tên tòa nhà lấy từ key kích hoạt hợp lệ; None = chưa kích hoạt.
    building_name: Mutex<Option<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    pub fn init(data_dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(data_dir.join("photos/temp"))?;
        let conn = db::open(&data_dir.join("parking.db"))?;
        // Ảnh tạm còn sót từ lần chạy trước (app tắt giữa chừng) không còn ý nghĩa.
        if let Ok(rd) = std::fs::read_dir(data_dir.join("photos/temp")) {
            for e in rd.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let machine_code = activation::machine_code();
        let building_name = match (&machine_code, repo::get_config(&conn, "activation_key")?) {
            (Ok(m), Some(key)) => activation::verify(m, &key),
            _ => None,
        };
        Ok(Self {
            machine_code,
            building_name: Mutex::new(building_name),
            db: Mutex::new(conn),
            data_dir,
            users: Mutex::new(HashMap::new()),
            client_session: uuid::Uuid::new_v4().to_string(),
            pending: Mutex::new(HashMap::new()),
            readers: Mutex::new(HashMap::new()),
            reader_status: Mutex::new(HashMap::new()),
        })
    }

    /// Thay đầu đọc của một hướng ("entry"/"exit"). Đầu đọc cũ bị thả -> luồng đọc tự dừng.
    pub fn set_reader(&self, direction: &str, handle: Option<ReaderHandle>) {
        let mut m = lock(&self.readers);
        let mut st = lock(&self.reader_status);
        match handle {
            Some(h) => {
                st.insert(direction.to_string(), false);
                m.insert(direction.to_string(), h);
            }
            None => {
                st.remove(direction);
                m.remove(direction);
            }
        };
    }

    pub fn set_reader_status(&self, direction: &str, connected: bool) {
        if let Some(s) = lock(&self.reader_status).get_mut(direction) {
            *s = connected;
        }
    }

    pub fn reader_status(&self, direction: &str) -> Option<bool> {
        lock(&self.reader_status).get(direction).copied()
    }

    pub fn building_name(&self) -> Option<String> {
        lock(&self.building_name).clone()
    }

    pub fn set_building_name(&self, name: String) {
        *lock(&self.building_name) = Some(name);
    }

    pub fn require_activated(&self) -> Result<()> {
        match self.building_name() {
            Some(_) => Ok(()),
            None => Err(AppError::msg("Phần mềm chưa được kích hoạt")),
        }
    }

    pub fn db(&self) -> MutexGuard<'_, Connection> {
        lock(&self.db)
    }

    pub fn set_user(&self, op: Option<Operator>) {
        let mut users = lock(&self.users);
        match op {
            Some(o) => users.insert(session_key(), (o, Instant::now())),
            None => users.remove(&session_key()),
        };
    }

    /// Người đang đăng nhập ở phiên hiện tại, hoặc None nếu chưa đăng nhập / hết hạn ca.
    pub fn current_user(&self) -> Option<Operator> {
        let mut users = lock(&self.users);
        users.retain(|_, (_, at)| at.elapsed() < SESSION_TTL);
        users.get(&session_key()).map(|(op, _)| op.clone())
    }

    pub fn require_user(&self) -> Result<Operator> {
        self.current_user().ok_or(AppError::Unauthenticated)
    }

    pub fn require_manager(&self) -> Result<Operator> {
        let op = self.require_user()?;
        if op.role == "manager" { Ok(op) } else { Err(AppError::Forbidden) }
    }

    /// Chụp 2 camera [biển số, người lái] của làn. Camera chưa nhập IP thì dùng ảnh giả lập.
    fn snap_pair(&self, lane: &str) -> Result<[Vec<u8>; 2]> {
        let cams = crate::commands::camera::load(&self.db())?.remove(lane).unwrap_or_default();
        let snap = |c: &crate::hardware::dahua::CamConfig| -> Result<Vec<u8>> {
            if c.ip.trim().is_empty() { MockCamera.capture_snapshot(lane) } else { DahuaCamera(c.clone()).capture_snapshot(lane) }
        };
        Ok([snap(&cams[0])?, snap(&cams[1])?])
    }

    /// Chụp cả 2 camera của làn, lưu ảnh tạm. Trả về (đường dẫn tạm, byte JPEG) theo thứ tự [biển số, người lái].
    pub fn capture_pair(&self, lane: &str) -> Result<(Temps, [Vec<u8>; 2])> {
        let [plate, driver] = self.snap_pair(lane)?;
        let dir = self.data_dir.join("photos/temp");
        let id = uuid::Uuid::new_v4();
        let temps = [dir.join(format!("{lane}_{id}.jpg")), dir.join(format!("{lane}_driver_{id}.jpg"))];
        std::fs::write(&temps[0], &plate)?;
        if let Err(e) = std::fs::write(&temps[1], &driver) {
            let _ = std::fs::remove_file(&temps[0]);
            return Err(e.into());
        }
        Ok((temps, [plate, driver]))
    }

    /// Chuyển ảnh tạm vào thư mục ảnh chính thức. Trả về đường dẫn tương đối [biển số, người lái].
    /// Lỗi giữa chừng thì gỡ lại ảnh đã chuyển.
    pub fn keep_photos(&self, temps: &Temps, at: NaiveDateTime, kind: &str, session_id: &str) -> Result<[String; 2]> {
        let rels = [
            crate::util::photo_rel(at, kind, session_id),
            crate::util::photo_rel(at, &format!("{kind}_driver"), session_id),
        ];
        let mut done: Vec<PathBuf> = Vec::new();
        for (temp, rel) in temps.iter().zip(&rels) {
            let abs = self.data_dir.join(rel);
            let res = abs.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::rename(temp, &abs));
            if let Err(e) = res {
                for d in &done {
                    let _ = std::fs::remove_file(d);
                }
                return Err(e.into());
            }
            done.push(abs);
        }
        Ok(rels)
    }

    /// Xóa ảnh đã lưu (khi ghi DB thất bại sau keep_photos).
    pub fn remove_photos(&self, rels: &[String; 2]) {
        for r in rels {
            let _ = std::fs::remove_file(self.data_dir.join(r));
        }
    }

    /// Đặt thao tác chờ cho làn; thao tác cũ của làn đó (nếu có) bị hủy và xóa ảnh tạm.
    pub fn set_pending(&self, lane: &str, p: Pending) {
        if let Some(old) = lock(&self.pending).insert(lane.to_string(), p) {
            old.cleanup();
        }
    }

    pub fn take_pending(&self, lane: &str) -> Option<Pending> {
        lock(&self.pending).remove(lane)
    }

    /// Hủy thao tác chờ và xóa ảnh tạm.
    pub fn discard_pending(&self, lane: &str) {
        if let Some(p) = self.take_pending(lane) {
            p.cleanup();
        }
    }

    /// Chụp lại cả 2 ảnh cho thao tác đang chờ, ghi đè ảnh tạm, trả về byte ảnh mới [biển số, người lái].
    pub fn recapture(&self, lane: &str) -> Result<[Vec<u8>; 2]> {
        let temps = lock(&self.pending)
            .get(lane)
            .map(|p| p.temps().clone())
            .ok_or_else(|| AppError::msg("Không có thao tác nào đang chờ trên làn này"))?;
        let bytes = self.snap_pair(lane)?;
        for (t, b) in temps.iter().zip(&bytes) {
            std::fs::write(t, b)?;
        }
        Ok(bytes)
    }
}

pub fn data_url(jpeg: &[u8]) -> String {
    format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    )
}
