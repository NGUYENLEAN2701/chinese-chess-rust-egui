//! Giao tiếp với engine cờ tướng (PikaRust hoặc Pikafish) qua giao thức UCI.
//!
//! - **PikaRust** (bản viết lại Pikafish bằng Rust): nhận file mạng qua tham số
//!   dòng lệnh `--eval-file`, không có tuỳ chọn UCI `EvalFile`, và chỉ in một dòng
//!   `info` khi tìm xong (không in dần theo từng độ sâu).
//! - **Pikafish** (C++): nhận file mạng qua `setoption name EvalFile`.
//!
//! Engine chạy như một tiến trình con. Một luồng nền đọc stdout của engine,
//! phân tích từng dòng thành [`Event`] rồi gửi về giao diện qua channel.
//! Mỗi lệnh `go` luôn kết thúc bằng đúng một dòng `bestmove`, nên các lượt tìm
//! được xếp hàng theo thứ tự (FIFO) để biết `bestmove` nào thuộc lượt nào.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

/// Điểm đánh giá, tính theo góc nhìn của bên đang đi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    /// Centipawn (1/100 quân tốt).
    Cp(i32),
    /// Chiếu bí sau N nước (âm nghĩa là bên đang đi bị chiếu bí).
    Mate(i32),
}

impl Score {
    pub fn negate(self) -> Score {
        match self {
            Score::Cp(v) => Score::Cp(-v),
            Score::Mate(v) => Score::Mate(-v),
        }
    }
}

/// Thông tin trong một dòng `info depth ...`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub depth: u32,
    pub score: Score,
    pub pv: Vec<String>,
    /// Phương án thứ mấy (1 là tốt nhất).
    pub multipv: u32,
    /// Số thế cờ mỗi giây (0 nếu engine không in).
    pub nps: u64,
}

/// Sự kiện từ engine gửi về.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Engine đã khởi động xong (`uciok`), kèm tên engine.
    Ready(String),
    Info(Info),
    /// Nước đi tốt nhất dạng UCI (ví dụ `h2e2`), `None` nếu hết nước đi.
    BestMove(Option<String>),
    /// Engine báo lỗi (ví dụ không tìm thấy file mạng NNUE).
    Error(String),
    /// Tiến trình engine đã thoát.
    Exited,
}

/// Cách giới hạn thời gian suy nghĩ của engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Depth(u32),
    MoveTime(u32),
    /// Độ sâu và thời gian (ms): engine dừng ở giới hạn nào đến trước.
    DepthTime(u32, u32),
    Infinite,
}

impl Limit {
    fn go_command(self) -> String {
        match self {
            Limit::Depth(d) => format!("go depth {d}"),
            Limit::MoveTime(ms) => format!("go movetime {ms}"),
            Limit::DepthTime(d, ms) => format!("go depth {d} movetime {ms}"),
            Limit::Infinite => "go infinite".to_string(),
        }
    }
}

/// Tuỳ chọn UCI người dùng chỉnh được.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Số luồng CPU engine dùng để tìm kiếm.
    pub threads: u32,
    /// Kích thước bảng băm (MB).
    pub hash_mb: u32,
}

/// Số luồng CPU của máy.
pub fn cpu_threads() -> u32 {
    thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1)
}

impl Default for Options {
    fn default() -> Self {
        Options {
            threads: (cpu_threads() / 2).clamp(1, 8),
            hash_mb: 128,
        }
    }
}

impl Options {
    pub const HASH_CHOICES: [u32; 10] = [16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192];

    /// Dạng chuỗi để lưu cấu hình, ví dụ `threads=4 hash=256`.
    pub fn to_config(self) -> String {
        format!("threads={} hash={}", self.threads, self.hash_mb)
    }

    pub fn from_config(s: &str) -> Options {
        let mut o = Options::default();
        for part in s.split_whitespace() {
            match part.split_once('=') {
                Some(("threads", v)) => o.threads = v.parse().unwrap_or(o.threads),
                Some(("hash", v)) => o.hash_mb = v.parse().unwrap_or(o.hash_mb),
                _ => {}
            }
        }
        o.threads = o.threads.clamp(1, 1024);
        o.hash_mb = o.hash_mb.clamp(1, 33_554_432);
        o
    }
}

/// Loại engine, nhận diện theo tên file chạy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavor {
    PikaRust,
    Pikafish,
}

impl Flavor {
    pub fn detect(path: &Path) -> Flavor {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if name.contains("pikarust") { Flavor::PikaRust } else { Flavor::Pikafish }
    }

    /// Engine có in `info` dần trong lúc tìm hay không. Nếu không, chế độ phân tích
    /// phải tự tăng dần độ sâu thay vì dùng `go infinite`.
    pub fn reports_progress(self) -> bool {
        self == Flavor::Pikafish
    }
}

/// File mạng NNUE cho PikaRust: `models/pikafish.nnue` hoặc `pikafish.nnue` cạnh file chạy.
fn pikarust_model(dir: &Path) -> Option<PathBuf> {
    [dir.join("models").join("pikafish.nnue"), dir.join("pikafish.nnue")]
        .into_iter()
        .find(|p| p.is_file())
}

pub struct Engine {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Event>,
    pub name: Option<String>,
    pub flavor: Flavor,
    alive: bool,
    /// Số phương án (MultiPV) đang đặt trong engine.
    lines: u32,
}

impl Engine {
    /// Khởi động engine. `wake` được gọi mỗi khi có sự kiện mới
    /// (dùng để yêu cầu egui vẽ lại khung hình).
    pub fn start(
        path: &Path,
        options: Options,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Engine, String> {
        let path = path
            .canonicalize()
            .map_err(|e| format!("Không tìm thấy engine '{}': {e}", path.display()))?;
        ensure_executable(&path)?;
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let flavor = Flavor::detect(&path);

        let mut cmd = Command::new(&path);
        if flavor == Flavor::PikaRust && std::env::var_os("PIKARUST_NNUE_FILE").is_none() {
            // Chỉ định rõ file mạng: nếu thiếu, PikaRust sẽ âm thầm chuyển sang
            // chế độ chỉ đếm quân (rất yếu), nên báo lỗi ngay thì hơn.
            let nnue = pikarust_model(&dir).ok_or_else(|| {
                format!("Không tìm thấy models/pikafish.nnue cạnh engine '{}'", path.display())
            })?;
            cmd.arg("--eval-file").arg(nnue);
        }
        let mut child = cmd
            // Engine tìm file mạng trong thư mục làm việc.
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Không chạy được engine '{}': {e}", path.display()))?;

        let stdin = child.stdin.take().ok_or("Không mở được stdin của engine")?;
        let stdout = child.stdout.take().ok_or("Không mở được stdout của engine")?;
        let (tx, rx) = mpsc::channel();

        thread::spawn(move || {
            let mut name = String::from("UCI engine");
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Some(n) = line.strip_prefix("id name ") {
                    name = n.trim().to_string();
                    continue;
                }
                let event = if line.trim() == "uciok" {
                    Some(Event::Ready(name.clone()))
                } else {
                    parse_line(&line)
                };
                if let Some(ev) = event {
                    if tx.send(ev).is_err() {
                        return;
                    }
                    wake();
                }
            }
            let _ = tx.send(Event::Exited);
            wake();
        });

        let mut engine = Engine {
            child,
            stdin,
            rx,
            name: None,
            flavor,
            alive: true,
            lines: 1,
        };

        let nnue = dir.join("pikafish.nnue");
        engine.send("uci");
        // PikaRust không có tuỳ chọn EvalFile (gửi sẽ bị báo lỗi).
        if flavor == Flavor::Pikafish && nnue.exists() {
            engine.send(&format!("setoption name EvalFile value {}", nnue.display()));
        }
        engine.set_options(options);
        engine.send("ucinewgame");
        Ok(engine)
    }

    /// Đặt Threads và Hash. Chỉ gọi khi engine không đang tìm nước đi.
    pub fn set_options(&mut self, options: Options) {
        self.send(&format!("setoption name Threads value {}", options.threads));
        self.send(&format!("setoption name Hash value {}", options.hash_mb));
        self.send("isready");
    }

    fn send(&mut self, cmd: &str) {
        if !self.alive {
            return;
        }
        if writeln!(self.stdin, "{cmd}").and_then(|_| self.stdin.flush()).is_err() {
            self.alive = false;
        }
    }

    /// Bắt đầu tìm nước đi cho thế cờ: FEN thế xuất phát + danh sách nước đi UCI.
    /// `searchmoves`: nếu có, engine chỉ xét nước đó ở gốc (để chấm điểm riêng từng nước).
    /// `lines`: số phương án tốt nhất cần trả về.
    pub fn go(&mut self, fen: &str, moves: &[String], limit: Limit, searchmoves: Option<&str>, lines: u32) {
        if lines != self.lines {
            self.lines = lines;
            self.send(&format!("setoption name MultiPV value {lines}"));
        }
        let mut pos = format!("position fen {fen}");
        if !moves.is_empty() {
            pos.push_str(" moves ");
            pos.push_str(&moves.join(" "));
        }
        self.send(&pos);
        let mut go = limit.go_command();
        if let Some(mv) = searchmoves {
            // `searchmoves` phải đứng cuối lệnh go.
            go.push_str(" searchmoves ");
            go.push_str(mv);
        }
        self.send(&go);
    }

    /// Yêu cầu dừng lượt tìm hiện tại (engine vẫn sẽ trả về một `bestmove`).
    pub fn stop(&mut self) {
        self.send("stop");
    }

    /// Lấy sự kiện tiếp theo nếu có, không chặn.
    pub fn poll(&mut self) -> Option<Event> {
        match self.rx.try_recv() {
            Ok(Event::Ready(name)) => {
                self.name = Some(name.clone());
                Some(Event::Ready(name))
            }
            Ok(Event::Exited) => {
                self.alive = false;
                Some(Event::Exited)
            }
            Ok(ev) => Some(ev),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                if self.alive {
                    self.alive = false;
                    Some(Event::Exited)
                } else {
                    None
                }
            }
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.send("stop");
        self.send("quit");
        // Cho engine một chút thời gian tự thoát, nếu không thì kill.
        for _ in 0..20 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Phân tích một dòng engine gửi về.
pub fn parse_line(line: &str) -> Option<Event> {
    let mut words = line.split_whitespace();
    match words.next()? {
        "bestmove" => {
            let mv = words.next()?;
            let mv = (mv != "(none)" && mv != "0000").then(|| mv.to_string());
            Some(Event::BestMove(mv))
        }
        "info" => {
            let rest: Vec<&str> = words.collect();
            if rest.first() == Some(&"string") {
                let msg = rest[1..].join(" ");
                // Engine không có MultiPV thì chỉ đưa ra một phương án, không phải lỗi.
                let is_error = msg.to_ascii_lowercase().contains("error") && !msg.contains("MultiPV");
                return is_error.then_some(Event::Error(msg));
            }
            let mut depth = None;
            let mut score = None;
            let mut pv = Vec::new();
            let mut multipv = 1;
            let mut nps = 0;
            let mut i = 0;
            while i < rest.len() {
                match rest[i] {
                    "depth" => depth = rest.get(i + 1).and_then(|s| s.parse().ok()),
                    "multipv" => multipv = rest.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(1),
                    "nps" => nps = rest.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(0),
                    // Điểm chặn trên / chặn dưới, chưa phải điểm thật.
                    "lowerbound" | "upperbound" => return None,
                    "score" => {
                        let v = rest.get(i + 2).and_then(|s| s.parse().ok());
                        score = match (rest.get(i + 1), v) {
                            (Some(&"cp"), Some(v)) => Some(Score::Cp(v)),
                            (Some(&"mate"), Some(v)) => Some(Score::Mate(v)),
                            _ => None,
                        };
                    }
                    "pv" => {
                        pv = rest[i + 1..].iter().map(|s| s.to_string()).collect();
                        break;
                    }
                    _ => {}
                }
                i += 1;
            }
            // Bỏ qua dòng "currmove" (không có score).
            match (depth, score) {
                (Some(depth), Some(score)) => Some(Event::Info(Info { depth, score, pv, multipv, nps })),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Trên Linux/macOS, file tải về có thể chưa có quyền thực thi: tự thêm `chmod +x`.
#[cfg(unix)]
fn ensure_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let mode = meta.permissions().mode();
    if mode & 0o111 == 0 {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o755)).map_err(
            |e| format!("Engine chưa có quyền thực thi, hãy chạy: chmod +x '{}' ({e})", path.display()),
        )?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn ensure_executable(_: &Path) -> Result<(), String> {
    Ok(())
}

/// Tên file Pikafish dựng sẵn cho hệ điều hành hiện tại.
fn binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Pikafish-Windows-x86-64-universal.exe"
    } else if cfg!(target_os = "macos") {
        "Pikafish-MacOS-universal"
    } else if cfg!(target_os = "android") {
        "Pikafish-Android-arm64-universal"
    } else {
        "Pikafish-Linux-x86-64-universal"
    }
}

/// Tên file PikaRust cho hệ điều hành hiện tại.
fn pikarust_name() -> &'static str {
    if cfg!(target_os = "windows") { "pikarust.exe" } else { "pikarust" }
}

/// Tìm engine theo thứ tự: biến môi trường `PIKARUST` rồi `PIKAFISH`; sau đó
/// `pikarust-engine/pikarust` (ưu tiên), rồi `pikafish-engine/<bản dựng sẵn>`,
/// trong thư mục làm việc, cạnh file chạy, hoặc trong dự án.
pub fn find_default_path() -> Option<PathBuf> {
    for var in ["PIKARUST", "PIKAFISH"] {
        if let Some(p) = std::env::var_os(var).map(PathBuf::from)
            && p.is_file()
        {
            return Some(p);
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd);
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        // target/release/co_tuong -> thư mục dự án ở hai cấp trên.
        dirs.extend(exe_dir.ancestors().take(3).map(Path::to_path_buf));
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

    let pikarust = dirs.iter().map(|d| d.join("pikarust-engine").join(pikarust_name()));
    let pikafish = dirs.iter().map(|d| d.join("pikafish-engine").join(binary_name()));
    pikarust.chain(pikafish).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_config_round_trip() {
        let o = Options { threads: 6, hash_mb: 512 };
        assert_eq!(Options::from_config(&o.to_config()), o);
        let d = Options::default();
        assert_eq!(Options::from_config("rác threads=abc"), d);
        assert_eq!(Options::from_config("threads=0 hash=64").threads, 1);
    }

    #[test]
    fn parse_info_and_bestmove() {
        let line = "info depth 8 seldepth 8 multipv 1 score cp 34 nodes 2972 nps 424571 \
                    hashfull 1 tbhits 0 time 7 pv b2e2 h7e7 h0g2";
        assert_eq!(
            parse_line(line),
            Some(Event::Info(Info {
                depth: 8,
                score: Score::Cp(34),
                pv: vec!["b2e2".into(), "h7e7".into(), "h0g2".into()],
                multipv: 1,
                nps: 424571,
            }))
        );
        assert_eq!(
            parse_line("info depth 5 seldepth 2 multipv 1 score mate -3 nodes 34 pv e7d7"),
            Some(Event::Info(Info { depth: 5, score: Score::Mate(-3), pv: vec!["e7d7".into()], multipv: 1, nps: 0 }))
        );
        assert!(matches!(
            parse_line("info depth 5 multipv 3 score cp 10 pv e7d7"),
            Some(Event::Info(Info { multipv: 3, .. }))
        ));
        assert_eq!(parse_line("info depth 5 multipv 1 score cp 10 lowerbound nodes 34 pv e7d7"), None);
        assert_eq!(
            parse_line("bestmove b2e2 ponder h9g7"),
            Some(Event::BestMove(Some("b2e2".into())))
        );
        assert_eq!(parse_line("bestmove (none)"), Some(Event::BestMove(None)));
        assert_eq!(parse_line("info string NNUE evaluation using pikafish.nnue enabled"), None);
        assert!(matches!(
            parse_line("info string ERROR: Network evaluation parameters ... not found"),
            Some(Event::Error(_))
        ));
        assert_eq!(parse_line("info depth 10 currmove h2e2 currmovenumber 1"), None);
    }

    #[test]
    fn go_commands() {
        assert_eq!(Limit::Depth(5).go_command(), "go depth 5");
        assert_eq!(Limit::MoveTime(1500).go_command(), "go movetime 1500");
        assert_eq!(Limit::DepthTime(12, 3000).go_command(), "go depth 12 movetime 3000");
    }

    #[test]
    fn detect_flavor() {
        assert_eq!(Flavor::detect(Path::new("/a/pikarust-engine/pikarust")), Flavor::PikaRust);
        assert_eq!(Flavor::detect(Path::new("C:\\x\\PikaRust.exe")), Flavor::PikaRust);
        assert_eq!(
            Flavor::detect(Path::new("/a/Pikafish-Linux-x86-64-universal")),
            Flavor::Pikafish
        );
        assert!(!Flavor::PikaRust.reports_progress());
    }

    #[test]
    fn parse_pikarust_output() {
        // PikaRust không in multipv/nps/time, và báo lỗi bằng "info string error: ...".
        assert_eq!(
            parse_line("info depth 16 seldepth 27 nodes 521165 hashfull 181 score cp 34 pv h2e2 h9g7"),
            Some(Event::Info(Info {
                depth: 16,
                score: Score::Cp(34),
                pv: vec!["h2e2".into(), "h9g7".into()],
                multipv: 1,
                nps: 0,
            }))
        );
        assert!(matches!(
            parse_line("info string error: option error: unknown option: EvalFile"),
            Some(Event::Error(_))
        ));
        assert_eq!(parse_line("info string error: option error: unknown option: MultiPV"), None);
    }

    /// Chạy thật với engine mặc định (PikaRust nếu có): `cargo test --release -- --ignored`
    #[test]
    #[ignore]
    fn real_engine_finds_a_move() {
        let path = find_default_path().expect("không tìm thấy pikarust-engine/ hay pikafish-engine/");
        let opts = Options { threads: 2, hash_mb: 32 };
        let mut e = Engine::start(&path, opts, || {}).unwrap();
        let start = crate::game::Board::initial().to_fen(crate::game::Side::Red);
        e.go(&start, &["h2e2".to_string()], Limit::Depth(8), None, 1);
        let start = std::time::Instant::now();
        loop {
            match e.poll() {
                Some(Event::BestMove(mv)) => {
                    let mv = mv.expect("phải có nước đi");
                    assert_eq!(mv.len(), 4, "{mv}");
                    break;
                }
                Some(Event::Error(err)) => panic!("{err}"),
                Some(Event::Exited) => panic!("engine thoát"),
                Some(_) => {}
                None => thread::sleep(std::time::Duration::from_millis(5)),
            }
            assert!(start.elapsed().as_secs() < 30, "engine quá chậm");
        }
        let name = e.name.as_deref().unwrap_or("").to_ascii_lowercase();
        assert!(name.contains("pikafish") || name.contains("pikarust"), "{name}");
    }
}
