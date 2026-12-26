//! Thư viện cờ trên mạng (cloud book) của chessdb.cn.
//!
//! API: `http://www.chessdb.cn/chessdb.php?action=queryall&board=<FEN>`
//! (xem https://chessdb.cn/cloudbook_api_en.html). Kết quả là các nước cách nhau bởi
//! `|`, mỗi nước gồm các mục `khoá:giá trị` cách nhau bởi `,`, ví dụ:
//!
//! ```text
//! move:c3c4,score:1,rank:2,note:! (44-02),winrate:1.87,drawrate:96.40,lossrate:1.73|move:...
//! ```
//!
//! Điểm tính theo bên đang đi. Hoặc một trong các chuỗi đặc biệt: `unknown` (thế cờ
//! chưa có trong thư viện), `invalid board`, `checkmate`, `stalemate`.
//!
//! Việc gọi mạng chạy ở một luồng riêng; kết quả được lưu đệm theo FEN.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// Địa chỉ mặc định; đặt biến môi trường `CHESSDB_URL` để dùng địa chỉ khác (ví dụ khi thử).
const DEFAULT_URL: &str = "http://www.chessdb.cn/chessdb.php";
/// Chờ tối đa cho một lần hỏi.
const TIMEOUT: Duration = Duration::from_secs(8);

/// Một nước trong thư viện.
#[derive(Clone, Debug, PartialEq)]
pub struct BookMove {
    /// Nước đi dạng UCI, ví dụ `h2e2`.
    pub uci: String,
    /// Điểm theo bên đang đi (centipawn).
    pub score: Option<i32>,
    /// 2 = nước tốt nhất, 1 = nước tốt, 0 = nước kém.
    pub rank: Option<i32>,
    /// Tỉ lệ thắng (%) của bên đi nước này.
    pub winrate: Option<f32>,
    /// Ghi chú của thư viện, ví dụ `! (44-02)`.
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BookResult {
    Moves(Vec<BookMove>),
    /// Thế cờ chưa có trong thư viện.
    Unknown,
    /// Ván đã kết thúc (`checkmate` / `stalemate`) hoặc thế cờ không hợp lệ.
    NoMoves(String),
    /// Lỗi mạng hoặc trả lời không hiểu được.
    Error(String),
}

impl BookResult {
    /// Nước máy đi theo thư viện: nước đầu tiên trong danh sách thư viện trả về
    /// (không xét điểm hay xếp loại). Không có nước nào thì `None` (để engine tự tìm).
    pub fn first(&self) -> Option<&BookMove> {
        match self {
            BookResult::Moves(moves) => moves.first(),
            _ => None,
        }
    }
}

/// Đọc câu trả lời của `queryall`.
pub fn parse_queryall(text: &str) -> BookResult {
    let text = text.trim().trim_end_matches('\0').trim();
    match text {
        "" => return BookResult::Error("thư viện không trả lời".into()),
        "unknown" => return BookResult::Unknown,
        "invalid board" | "checkmate" | "stalemate" => return BookResult::NoMoves(text.into()),
        _ => {}
    }
    let mut moves = Vec::new();
    for item in text.split('|').map(str::trim).filter(|s| !s.is_empty()) {
        let mut m = BookMove { uci: String::new(), score: None, rank: None, winrate: None, note: String::new() };
        for field in item.split(',') {
            let Some((k, v)) = field.split_once(':') else { continue };
            let v = v.trim();
            match k.trim() {
                "move" => m.uci = v.to_string(),
                "score" => m.score = v.parse().ok(),
                "rank" => m.rank = v.parse().ok(),
                "winrate" => m.winrate = v.parse().ok(),
                "note" => m.note = v.to_string(),
                _ => {}
            }
        }
        let valid = m.uci.len() == 4 && m.uci.is_ascii();
        if !valid {
            return BookResult::Error(format!("trả lời không hiểu được: {}", truncate(text, 60)));
        }
        moves.push(m);
    }
    // Giữ nguyên thứ tự của thư viện.
    BookResult::Moves(moves)
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Khoá tra cứu: phần bàn cờ và bên đi của FEN (bỏ các trường phía sau).
pub fn book_key(fen: &str) -> String {
    fen.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
}

pub enum Entry {
    Pending(Instant),
    Done(BookResult),
}

pub struct CloudBook {
    tx: Sender<String>,
    rx: Receiver<(String, BookResult)>,
    cache: HashMap<String, Entry>,
}

impl CloudBook {
    /// `repaint` được gọi khi có kết quả mới (để giao diện vẽ lại).
    pub fn new(repaint: impl Fn() + Send + 'static) -> CloudBook {
        let (req_tx, req_rx) = mpsc::channel::<String>();
        let (res_tx, res_rx) = mpsc::channel();
        let url = std::env::var("CHESSDB_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
        thread::spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(TIMEOUT))
                .http_status_as_error(false)
                .build()
                .into();
            for key in req_rx {
                let result = match agent
                    .get(&url)
                    .query("action", "queryall")
                    .query("board", &key)
                    .call()
                {
                    Ok(mut resp) if resp.status().is_success() => match resp.body_mut().read_to_string() {
                        Ok(text) => parse_queryall(&text),
                        Err(e) => BookResult::Error(e.to_string()),
                    },
                    Ok(resp) => BookResult::Error(format!("HTTP {}", resp.status())),
                    Err(e) => BookResult::Error(e.to_string()),
                };
                if res_tx.send((key, result)).is_err() {
                    break;
                }
                repaint();
            }
        });
        CloudBook { tx: req_tx, rx: res_rx, cache: HashMap::new() }
    }

    /// Nhận các kết quả đã về.
    pub fn poll(&mut self) {
        while let Ok((key, result)) = self.rx.try_recv() {
            self.cache.insert(key, Entry::Done(result));
        }
    }

    /// Kết quả (hoặc trạng thái đang hỏi) của thế cờ `fen`; tự gửi yêu cầu nếu chưa hỏi.
    /// Lỗi mạng được giữ lại cho tới khi gọi `retry`.
    pub fn lookup(&mut self, fen: &str) -> &Entry {
        let key = book_key(fen);
        if !self.cache.contains_key(&key) {
            let _ = self.tx.send(key.clone());
            self.cache.insert(key.clone(), Entry::Pending(Instant::now()));
        }
        &self.cache[&key]
    }

    /// Hỏi lại thế cờ này (ví dụ sau khi gặp lỗi mạng).
    pub fn retry(&mut self, fen: &str) {
        let key = book_key(fen);
        let _ = self.tx.send(key.clone());
        self.cache.insert(key, Entry::Pending(Instant::now()));
    }
}

/// Đang chờ quá lâu thì coi như không có nước (để engine đi).
pub fn timed_out(entry: &Entry) -> bool {
    matches!(entry, Entry::Pending(t) if t.elapsed() > TIMEOUT + Duration::from_secs(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "move:h2e2,score:2,rank:2,note:! (44-02),winrate:52.10,drawrate:40.00,lossrate:7.90|\
                          move:c3c4,score:1,rank:2,note:! (44-02),winrate:1.87,drawrate:96.40,lossrate:1.73|\
                          move:b2h9,score:-308,rank:0,note:? (00-00),winrate:0.00,drawrate:0.00,lossrate:100.00";

    #[test]
    fn parses_moves() {
        let BookResult::Moves(m) = parse_queryall(SAMPLE) else { panic!() };
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].uci, "h2e2");
        assert_eq!(m[1].note, "! (44-02)");
        assert_eq!(m[1].winrate, Some(1.87));
        assert_eq!(m[2].score, Some(-308));
        assert_eq!(parse_queryall(SAMPLE).first().unwrap().uci, "h2e2");
        // Giữ thứ tự thư viện trả về, kể cả khi nước đầu điểm thấp hơn.
        let odd = parse_queryall("move:b2h9,score:-308,rank:0,note:?|move:h2e2,score:2,rank:2");
        assert_eq!(odd.first().unwrap().uci, "b2h9");
    }

    #[test]
    fn special_answers() {
        assert_eq!(parse_queryall("unknown\n"), BookResult::Unknown);
        assert_eq!(parse_queryall("checkmate"), BookResult::NoMoves("checkmate".into()));
        assert!(matches!(parse_queryall("<html>"), BookResult::Error(_)));
        assert!(matches!(parse_queryall(""), BookResult::Error(_)));
        assert!(BookResult::Unknown.first().is_none());
        assert_eq!(book_key("rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w - - 0 1"),
                   "rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w");
    }

    /// Thử luồng mạng với một server giả lập (chạy: `cargo test -- --ignored mock_server`).
    #[test]
    #[ignore]
    fn mock_server() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = SAMPLE;
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            req
        });
        // SAFETY: test chạy một mình (ignored), không luồng nào khác đọc biến môi trường.
        unsafe { std::env::set_var("CHESSDB_URL", format!("http://{addr}/chessdb.php")) };
        let mut book = CloudBook::new(|| {});
        let fen = "rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w - - 0 1";
        assert!(matches!(book.lookup(fen), Entry::Pending(_)));
        let start = Instant::now();
        loop {
            book.poll();
            if let Entry::Done(r) = book.lookup(fen) {
                assert_eq!(r.first().unwrap().uci, "h2e2");
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(10));
        }
        let req = server.join().unwrap();
        assert!(req.starts_with("GET /chessdb.php?action=queryall&board="), "{req}");
        assert!(req.contains("RNBAKABNR"), "{req}");
        assert!(!req.contains("0%201"), "chỉ gửi bàn cờ và bên đi: {req}");
    }
}
