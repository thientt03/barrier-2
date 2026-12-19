//! Đọc biển số từ ảnh camera: PaddleOCR (ONNX, Apache-2.0) tìm + đọc chữ trong ảnh,
//! rồi chỉ giữ đoạn chữ khớp mẫu biển số Việt Nam. Kết quả chỉ để điền sẵn — bảo vệ vẫn sửa tay.
use paddle_ocr_rs::{ocr_lite::OcrLite, ocr_result::Point};
use std::sync::{Mutex, OnceLock};

static ENGINE: OnceLock<Option<Mutex<OcrLite>>> = OnceLock::new();

fn engine() -> Option<&'static Mutex<OcrLite>> {
    ENGINE
        .get_or_init(|| {
            let mut ocr = OcrLite::new();
            match ocr.init_models_from_memory(
                include_bytes!("../models/det.onnx"),
                include_bytes!("../models/cls.onnx"),
                include_bytes!("../models/rec.onnx"),
                2,
            ) {
                Ok(()) => Some(Mutex::new(ocr)),
                Err(e) => {
                    eprintln!("OCR: không nạp được mô hình: {e}");
                    None
                }
            }
        })
        .as_ref()
}

/// Nạp mô hình sẵn lúc mở app để xe đầu tiên không phải chờ.
pub fn warm_up() {
    std::thread::spawn(|| {
        engine();
    });
}

/// Đọc biển số trong ảnh JPEG. None nếu không thấy chữ nào khớp mẫu biển số.
pub fn read_plate(jpeg: &[u8]) -> Option<String> {
    let img = image::load_from_memory(jpeg).ok()?.to_rgb8();
    let res = engine()?.lock().ok()?.detect(&img, 50, 1024, 0.5, 0.3, 1.6, false, false).ok()?;
    let lines: Vec<Line> = res
        .text_blocks
        .iter()
        .map(|b| Line { text: b.text.clone(), score: b.text_score, bbox: bbox(&b.box_points) })
        .collect();
    best_plate(&lines)
}

struct Line {
    text: String,
    score: f32,
    bbox: [f32; 4], // x0, y0, x1, y1
}

fn bbox(pts: &[Point]) -> [f32; 4] {
    let xs = pts.iter().map(|p| p.x as f32);
    let ys = pts.iter().map(|p| p.y as f32);
    [
        xs.clone().fold(f32::MAX, f32::min),
        ys.clone().fold(f32::MAX, f32::min),
        xs.fold(0.0, f32::max),
        ys.fold(0.0, f32::max),
    ]
}

/// b là dòng thứ 2 của cùng tấm biển với a (biển xe máy / biển ô tô vuông): nằm ngay dưới, chồng nhau theo chiều ngang.
fn below(a: &Line, b: &Line) -> bool {
    let ([ax0, ay0, ax1, ay1], [bx0, by0, bx1, _]) = (a.bbox, b.bbox);
    let h = ay1 - ay0;
    let overlap = ax1.min(bx1) - ax0.max(bx0);
    by0 > ay0 + h / 2.0 && by0 - ay1 < h && overlap > 0.5 * (ax1 - ax0).min(bx1 - bx0)
}

fn best_plate(lines: &[Line]) -> Option<String> {
    let mut best: Option<(f32, String)> = None;
    let mut consider = |score: f32, plate: Option<String>| {
        if let Some(p) = plate {
            if best.as_ref().map_or(true, |b| score > b.0) {
                best = Some((score, p));
            }
        }
    };
    for a in lines {
        consider(a.score, parse_plate(&a.text, None));
        for b in lines.iter().filter(|b| below(a, b)) {
            consider(a.score.min(b.score), parse_plate(&a.text, Some(&b.text)));
        }
    }
    best.map(|b| b.1)
}

fn clean(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

/// Ở vị trí bắt buộc là số: sửa các nhầm lẫn hay gặp của OCR (O→0, I→1).
fn digits(s: &str) -> Option<String> {
    s.chars()
        .map(|c| match c {
            'O' | 'D' | 'Q' => Some('0'),
            'I' | 'L' => Some('1'),
            c if c.is_ascii_digit() => Some(c),
            _ => None,
        })
        .collect()
}

/// Ghép + kiểm tra theo mẫu biển VN: 2 số tỉnh, seri (1–2 chữ, hoặc chữ+số với xe máy), 4–5 số.
/// `tail` = dòng dưới khi biển 2 dòng. Trả về dạng "30A-123.45" hoặc "29-B1 123.45".
fn parse_plate(head: &str, tail: Option<&str>) -> Option<String> {
    let h = clean(head);
    let (series, num) = match tail {
        Some(t) => (h, clean(t)),
        None => {
            if h.len() < 7 {
                return None;
            }
            // 1 dòng: seri dài 4 khi ký tự thứ 4 là chữ (51LD) hoặc còn lại 6 số (29B1 + 12345).
            let n = if h.as_bytes()[3].is_ascii_alphabetic() || h.len() - 3 >= 6 { 4 } else { 3 };
            (h[..n].to_string(), h[n..].to_string())
        }
    };
    if !(3..=4).contains(&series.len()) || !(4..=5).contains(&num.len()) {
        return None;
    }
    let province = digits(&series[..2])?;
    let letter = &series[2..3];
    let extra = &series[3..];
    if !letter.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let num = digits(&num)?;
    let num = if num.len() == 5 { format!("{}.{}", &num[..3], &num[3..]) } else { num };
    Some(if extra.chars().any(|c| c.is_ascii_digit()) {
        format!("{province}-{letter}{extra} {num}") // xe máy: 29-B1 123.45
    } else {
        format!("{province}{letter}{extra}-{num}") // ô tô: 30A-123.45, 51LD-123.45
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, y: f32) -> Line {
        Line { text: text.into(), score: 0.9, bbox: [100.0, y, 300.0, y + 40.0] }
    }

    #[test]
    fn parses_vn_plates() {
        assert_eq!(parse_plate("30A-123.45", None).as_deref(), Some("30A-123.45"));
        assert_eq!(parse_plate("51LD 12345", None).as_deref(), Some("51LD-123.45"));
        assert_eq!(parse_plate("29B1-12345", None).as_deref(), Some("29-B1 123.45"));
        assert_eq!(parse_plate("30A-1234", None).as_deref(), Some("30A-1234"));
        assert_eq!(parse_plate("29-B1", Some("123.45")).as_deref(), Some("29-B1 123.45"));
        assert_eq!(parse_plate("3OA", Some("I23.45")).as_deref(), Some("30A-123.45"));
        assert_eq!(parse_plate("HELLO WORLD", None), None);
        assert_eq!(parse_plate("29B1", None), None);
        assert_eq!(parse_plate("2025-12-19", None), None);
    }

    #[test]
    fn joins_two_line_plate() {
        let lines = [line("CAMERA 01", 0.0), line("29-B1", 200.0), line("123.45", 245.0)];
        assert_eq!(best_plate(&lines).as_deref(), Some("29-B1 123.45"));
        // Dòng không nằm ngay dưới thì không ghép.
        let far = [line("29-B1", 0.0), line("123.45", 300.0)];
        assert_eq!(best_plate(&far), None);
    }

    /// Chạy thật mô hình trên ảnh mẫu: cargo test ocr_sample -- --ignored (đặt ảnh tại /tmp/plate.jpg)
    #[test]
    #[ignore]
    fn ocr_sample() {
        let path = std::env::var("PLATE_IMG").unwrap_or("/tmp/plate.jpg".into());
        println!("=> {:?}", read_plate(&std::fs::read(path).unwrap()));
    }
}
