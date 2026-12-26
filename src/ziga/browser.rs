//! Mở Ziga trong một cửa sổ Chrome/Chromium riêng và nghe dữ liệu ván cờ.
//!
//! App chỉ đọc qua cổng gỡ lỗi (DevTools) của chính trình duyệt đó: không chèn mã vào trang,
//! không sửa hay gửi gì thay người chơi.

use super::recorder::{Event, Recorder};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

pub enum Update {
    /// Đã nối được vào trang Ziga.
    Connected,
    Game(Event),
    /// Cửa sổ chơi đã đóng (hoặc không mở được, kèm lý do).
    Closed(Option<String>),
}

pub type Shared = Arc<Mutex<Recorder>>;

fn url() -> String {
    // Phải là trang chủ: trang /co-tuong không tải CAPTCHA nên không đăng nhập được.
    std::env::var("ZIGA_URL").unwrap_or_else(|_| "https://zigavn.com/".into())
}

fn data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        Some(PathBuf::from(home).join(".local/share"))
    });
    base.unwrap_or_default().join("ziga-chess-sp")
}

/// Trình duyệt nhân Chromium có trên máy. Biến `ZIGA_BROWSER` để chỉ định riêng.
fn find_browser() -> Option<Command> {
    if let Some(p) = std::env::var_os("ZIGA_BROWSER") {
        return Some(Command::new(p));
    }
    let names = [
        "google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "brave-browser",
        "microsoft-edge", "microsoft-edge-stable", "vivaldi-stable",
    ];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let on_path = names.iter().flat_map(|n| std::env::split_paths(&path).map(move |d| d.join(n)));
    let fixed = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    ];
    if let Some(p) = on_path.chain(fixed.iter().map(PathBuf::from)).find(|p| p.is_file()) {
        return Some(Command::new(p));
    }
    // Bản cài bằng Flatpak.
    ["com.google.Chrome", "org.chromium.Chromium", "com.brave.Browser"].iter().find_map(|id| {
        let installed = Command::new("flatpak")
            .args(["info", id])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        installed.then(|| {
            let mut c = Command::new("flatpak");
            c.arg("run").arg(format!("--filesystem={}:create", data_dir().display())).arg(id);
            c
        })
    })
}

/// Mở cửa sổ chơi và nghe tới khi nó đóng. Chạy ở luồng riêng.
pub fn play(shared: Shared, tx: Sender<Update>, wake: impl Fn()) {
    let result = run(&shared, &tx, &wake);
    let mut out = Vec::new();
    shared.lock().unwrap().interrupt("Cửa sổ chơi đóng khi ván chưa xong.", &mut out);
    for e in out {
        let _ = tx.send(Update::Game(e));
    }
    let _ = tx.send(Update::Closed(result.err()));
    wake();
}

fn run(shared: &Shared, tx: &Sender<Update>, wake: &impl Fn()) -> Result<(), String> {
    let mut cmd = find_browser().ok_or(
        "Không tìm thấy Chrome hay Chromium (Firefox không dùng được cho việc này). Cài bằng: sudo apt install chromium",
    )?;
    // Hồ sơ riêng: Chrome không cho nghe trên hồ sơ chính. Đăng nhập Ziga một lần là được nhớ.
    let profile = data_dir().join("browser");
    std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|l| l.local_addr())
        .map_err(|e| e.to_string())?
        .port();
    cmd.arg(format!("--remote-debugging-port={port}"))
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(["--no-first-run", "--no-default-browser-check", "--window-size=1100,800"])
        .arg(format!("--app={}", url()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("Không mở được trình duyệt: {e}"))?;
    let started = Instant::now();
    let mut connected = false;
    // Trang có thể được mở lại hoặc tải lại, nên nối lại tới khi trình duyệt tắt.
    while alive(&mut child) {
        match page_socket(port) {
            Some(ws) => {
                connected = true;
                let _ = tx.send(Update::Connected);
                wake();
                let _ = listen(ws, shared, tx, wake);
            }
            None if !connected && started.elapsed() > Duration::from_secs(40) => {
                return Err("Trình duyệt đã mở nhưng app không nối vào được.".into());
            }
            None => {}
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    if connected {
        Ok(())
    } else {
        Err("Cửa sổ chơi đóng ngay khi mở. Nếu cửa sổ Ziga cũ còn đó, hãy đóng nó rồi bấm Chơi lại.".into())
    }
}

fn alive(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(None))
}

/// Tìm trang Ziga và mở kênh DevTools tới nó.
fn page_socket(port: u16) -> Option<WebSocket<TcpStream>> {
    let connect = || {
        let s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        Some(s)
    };
    let mut s = connect()?;
    write!(s, "GET /json/list HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").ok()?;
    let pages = http_json(&mut s)?;
    let home = url();
    let host = home.split('/').nth(2)?;
    let page = pages.as_array()?.iter().find(|p| {
        p["type"] == "page" && p["url"].as_str().and_then(|u| u.split('/').nth(2)).is_some_and(|h| h == host)
    })?;
    let ws_url = page["webSocketDebuggerUrl"].as_str()?;
    let (ws, _) = tungstenite::client(ws_url, connect()?).ok()?;
    ws.get_ref().set_read_timeout(None).ok()?;
    Some(ws)
}

/// Đọc trả lời HTTP có `Content-Length` (DevTools có thể giữ kết nối, nên không đọc tới hết).
fn http_json(s: &mut TcpStream) -> Option<Value> {
    let mut buf = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
            let len: usize = head.lines().find_map(|l| l.strip_prefix("content-length:"))?.trim().parse().ok()?;
            if let Some(body) = buf.get(end + 4..end + 4 + len) {
                return serde_json::from_slice(body).ok();
            }
        }
        match s.read(&mut chunk).ok()? {
            0 => return None,
            n => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

fn listen(
    mut ws: WebSocket<TcpStream>,
    shared: &Shared,
    tx: &Sender<Update>,
    wake: &impl Fn(),
) -> Result<(), Box<dyn std::error::Error>> {
    // Không cần nội dung các file tải về: giữ bộ đệm nhỏ cho nhẹ máy.
    let enable = json!({"id": 1, "method": "Network.enable",
        "params": {"maxTotalBufferSize": 100_000, "maxResourceBufferSize": 50_000}});
    ws.send(Message::text(enable.to_string()))?;
    loop {
        let Message::Text(text) = ws.read()? else { continue };
        // Lọc nhanh trước khi phân tích JSON: đa số sự kiện là tải ảnh, quảng cáo.
        if !text.contains("Network.webSocketFrame") {
            continue;
        }
        let v: Value = serde_json::from_str(&text)?;
        let frame = &v["params"]["response"];
        if frame["opcode"] != 2 {
            continue;
        }
        let Some(data) = frame["payloadData"].as_str().and_then(base64) else { continue };
        let mut rec = shared.lock().unwrap();
        let events = match v["method"].as_str() {
            Some("Network.webSocketFrameSent") => {
                rec.sent(&data);
                Vec::new()
            }
            Some("Network.webSocketFrameReceived") => rec.received(&data),
            _ => Vec::new(),
        };
        drop(rec);
        for e in events {
            tx.send(Update::Game(e))?;
            wake();
        }
    }
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for b in s.bytes().filter(|b| *b != b'=') {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_decodes() {
        assert_eq!(super::base64("AAUc/w==").unwrap(), [0, 5, 28, 255]);
        assert_eq!(super::base64("eGlu").unwrap(), b"xin");
        assert!(super::base64("a b").is_none());
    }
}
