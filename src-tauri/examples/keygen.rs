//! Tool cấp key kích hoạt — CHỈ chạy trên máy vendor, không đóng gói cho khách.
//!
//!   cargo run --example keygen -- init                         # tạo cặp khóa (1 lần duy nhất)
//!   cargo run --example keygen -- issue ABCD-EFGH-JKLM-NPQR "Chung cư ABC"
//!
//! Private key lưu ở ~/.parking-keygen/private.key — BACKUP 2 nơi offline, mất là không cấp key được nữa.
//! Mỗi key đã cấp được ghi vào ~/.parking-keygen/issued.csv.

use ed25519_dalek::SigningKey;
use parking_app_lib::activation;
use std::io::Write;
use std::path::PathBuf;

fn dir() -> PathBuf {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).expect("không tìm thấy thư mục home");
    PathBuf::from(home).join(".parking-keygen")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let key_path = dir().join("private.key");
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["init"] => {
            if key_path.exists() {
                eprintln!("Đã có {} — không ghi đè (ghi đè = mọi key đã cấp mất hiệu lực).", key_path.display());
                std::process::exit(1);
            }
            let mut seed = [0u8; 32];
            getrandom::getrandom(&mut seed).expect("không lấy được số ngẫu nhiên");
            std::fs::create_dir_all(dir()).unwrap();
            std::fs::write(&key_path, hex(&seed)).unwrap();
            let pk = SigningKey::from_bytes(&seed).verifying_key().to_bytes();
            println!("Đã tạo {}", key_path.display());
            println!("Dán vào src-tauri/src/activation.rs:\n");
            println!("const PUBLIC_KEY: [u8; 32] = {pk:?};");
        }
        ["issue", machine, name] => {
            let seed = std::fs::read_to_string(&key_path).expect("chưa có private key — chạy `init` trước");
            let seed: [u8; 32] = unhex(seed.trim()).try_into().expect("private.key hỏng");
            let machine = machine.trim().to_uppercase();
            let key = activation::issue(&SigningKey::from_bytes(&seed), &machine, name);
            let mut log = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("issued.csv")).unwrap();
            writeln!(log, "{},{},\"{}\"", chrono::Local::now().format("%Y-%m-%d %H:%M"), machine, name.trim().replace('"', "\"\"")).unwrap();
            println!("{key}");
        }
        _ => {
            eprintln!("Dùng:\n  keygen init\n  keygen issue <MÃ-MÁY> \"<Tên tòa nhà>\"");
            std::process::exit(2);
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("private.key hỏng")).collect()
}
