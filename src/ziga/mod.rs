//! Chơi trên Ziga (zigavn.com) và tự lưu ván ra file `.cotuong`.
//!
//! `browser` mở cửa sổ chơi và nghe dữ liệu, `recorder` dựng lại ván từ các gói tin.
//! Ván đang đánh không được đưa lên bàn cờ của app, và engine nghỉ tới khi hết ván,
//! để app không thành công cụ hỗ trợ trong lúc thi đấu.

mod browser;
mod recorder;

use crate::game::{Game, SAVE_EXT, Side};
use crate::record::GameInfo;
use browser::{Shared, Update};
use recorder::{Event, Finished};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

/// Ván đã lưu xong, sẵn sàng để xem lại.
pub struct SavedGame {
    pub game: Game,
    pub info: GameInfo,
    pub path: PathBuf,
    /// Bên mà người dùng cầm (`None` nếu chỉ xem).
    pub my_side: Option<Side>,
}

#[derive(Default)]
pub struct Ziga {
    recorder: Shared,
    session: Option<Receiver<Update>>,
    pub dir: PathBuf,
    /// Lưu cả ván chỉ vào xem.
    pub save_watched: bool,
    /// Dòng trạng thái, và có phải lỗi không.
    pub status: (String, bool),
    /// Ván lưu gần nhất chưa mở lên bàn cờ.
    pub last: Option<SavedGame>,
}

pub fn default_dir() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    home.map(PathBuf::from).unwrap_or_default().join("Documents").join("Ziga")
}

impl Ziga {
    pub fn new(dir: PathBuf, save_watched: bool) -> Ziga {
        Ziga { dir, save_watched, ..Default::default() }
    }

    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }

    /// Người dùng đang đánh dở một ván trên Ziga.
    pub fn playing(&self) -> bool {
        self.is_open() && self.recorder.lock().unwrap().my_side().is_some()
    }

    pub fn start(&mut self, wake: impl Fn() + Send + 'static) {
        let (tx, rx) = channel();
        self.session = Some(rx);
        self.status = ("Đang mở Ziga…".into(), false);
        let shared = self.recorder.clone();
        std::thread::spawn(move || browser::play(shared, tx, wake));
    }

    /// Xử lý các tin mới. Trả `true` nếu có ván vừa lưu (nằm ở `last`).
    pub fn poll(&mut self) -> bool {
        let updates: Vec<Update> = self.session.iter().flat_map(|rx| rx.try_iter()).collect();
        let mut saved = false;
        for u in updates {
            match u {
                Update::Connected => self.status = ("Đã nối với Ziga, vào bàn chơi như thường.".into(), false),
                Update::Game(Event::Started) => self.status = ("Đang ghi ván…".into(), false),
                Update::Game(Event::Moved) => {}
                Update::Game(Event::Ignored(why)) => self.status = (why.into(), false),
                Update::Game(Event::Finished(f)) => saved |= self.finished(f),
                Update::Closed(reason) => {
                    self.session = None;
                    match reason {
                        Some(e) => self.status = (e, true),
                        // Giữ lại thông báo "Đã lưu" hoặc lỗi lưu nếu có.
                        None if self.last.is_none() && !self.status.1 && !self.status.0.starts_with("Đã lưu") => {
                            self.status = ("Cửa sổ Ziga đã đóng.".into(), false)
                        }
                        None => {}
                    }
                }
            }
        }
        saved
    }

    /// Nhật ký ngắn của ván đang ghi, để biết app có đang ghi hay không.
    pub fn live_summary(&self) -> Option<String> {
        let rec = self.recorder.lock().unwrap();
        let (red, black) = rec.names()?;
        let name = |s: &str| if s.is_empty() { "?".to_string() } else { s.to_string() };
        Some(format!("{} – {}: {} nước", name(red), name(black), rec.game()?.history.len()))
    }

    fn finished(&mut self, f: Finished) -> bool {
        if f.my_side.is_none() && !self.save_watched {
            self.status = ("Ván vừa xem đã xong (không lưu).".into(), false);
            return false;
        }
        let (game, mut info) = cut_after_ruling(f.game, f.info);
        info.fill_now();
        match save_new(&self.dir, &game, &info) {
            Ok(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.status = (format!("Đã lưu: {name}"), false);
                self.last = Some(SavedGame { game, info, path, my_side: f.my_side });
                true
            }
            Err(e) => {
                self.status = (format!("Không lưu được ván: {e}"), true);
                // Vẫn giữ ván để người dùng mở lên và lưu chỗ khác.
                self.last = Some(SavedGame { game, info, path: PathBuf::new(), my_side: f.my_side });
                true
            }
        }
    }
}

/// App xử hoà / thua khi thế cờ lặp lần 4 và không cho đi tiếp, còn Ziga có thể xử khác.
/// Cắt ván ở phán quyết để file mở lại được, phần sau ghi vào ghi chú.
fn cut_after_ruling(full: Game, mut info: GameInfo) -> (Game, GameInfo) {
    let cut = full.history.iter().position(|r| r.ruling.is_some()).map_or(full.history.len(), |i| i + 1);
    if cut == full.history.len() {
        return (full, info);
    }
    let extra: Vec<String> = full.history[cut..].iter().map(|r| format!("{}{}", r.notation, r.suffix())).collect();
    if !info.notes.is_empty() {
        info.notes.push('\n');
    }
    info.notes.push_str(&format!(
        "App xử ván kết thúc ở đây do lặp thế cờ, nhưng trên Ziga còn đi tiếp: {}",
        extra.join(" ")
    ));
    let mut game = Game::from_position(full.start_board.clone(), full.start_turn);
    for r in &full.history[..cut] {
        game.play(r.mv);
    }
    (game, info)
}

/// Lưu ra file mới, không bao giờ đè file có sẵn.
fn save_new(dir: &Path, game: &Game, info: &GameInfo) -> Result<PathBuf, String> {
    use std::io::{ErrorKind, Write};
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = info.compose(&game.to_save_text());
    let base = chrono::Local::now().format("Ziga %Y-%m-%d %H-%M").to_string();
    for n in 1..1000 {
        let name = if n == 1 { format!("{base}.{SAVE_EXT}") } else { format!("{base} ({n}).{SAVE_EXT}") };
        let path = dir.join(name);
        match std::fs::File::create_new(&path) {
            Ok(mut f) => return f.write_all(text.as_bytes()).map(|()| path).map_err(|e| e.to_string()),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("quá nhiều file trùng tên".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Move, Status};
    use crate::record::Outcome;

    fn game(moves: &str) -> Game {
        let mut g = Game::default();
        for m in moves.split_whitespace() {
            if g.ruling().is_some() {
                g.status = Status::Playing;
            }
            assert!(g.play(Move::from_uci(m).unwrap()), "{m}");
        }
        g
    }

    #[test]
    fn finished_game_is_saved_and_reopens() {
        let dir = std::env::temp_dir().join(format!("ct-ziga-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut z = Ziga { dir: dir.clone(), ..Default::default() };
        let done = |my_side, moves: &str| Finished {
            game: game(moves),
            info: GameInfo { red: "An".into(), result: Outcome::RedWins, ..Default::default() },
            my_side,
        };
        // Chỉ xem: không lưu.
        assert!(!z.finished(done(None, "h2e2")));
        assert!(!dir.exists());
        // Hai ván liền trong một phút: hai file.
        assert!(z.finished(done(Some(Side::Red), "h2e2 h9g7")));
        let first = z.last.take().unwrap().path;
        // Ván đi tiếp sau phán quyết lặp thế: vẫn phải mở lại được.
        let long = format!("{}h2e2 h9g7", "a0a1 a9a8 a1a0 a8a9 ".repeat(5));
        assert!(z.finished(done(Some(Side::Black), &long)));
        let second = z.last.take().unwrap();
        assert_ne!(first, second.path);
        assert!(second.info.notes.contains("C2=5"));
        for p in [first, second.path] {
            let (info, rest) = GameInfo::extract(&std::fs::read_to_string(p).unwrap());
            assert_eq!(info.red, "An");
            assert!(!Game::from_save_text(&rest).unwrap().history.is_empty());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
