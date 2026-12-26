//! Biên bản ván đấu: ngày giờ, giải đấu, hai đấu thủ, kết quả, ghi chú.
//!
//! Được lưu ở đầu file ván cờ, mỗi mục một dòng `Khoá: giá trị` (ghi chú nhiều
//! dòng thì mỗi dòng một `Note:`), trước dòng `FEN:`:
//!
//! ```text
//! # Ván cờ tướng (co_tuong)
//! Date: 20/12/2026
//! Time: 07:47
//! Event: Giải cờ tướng Cà Mau mở rộng
//! Round: 3
//! Site: Nhà văn hoá
//! Red: Nguyễn Văn A
//! Black: Trần Văn B
//! Result: 1-0
//! Note: Đỏ chủ động từ khai cuộc.
//! FEN: ...
//! Moves: ...
//! ```

/// Kết quả ván đấu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Unknown,
    RedWins,
    Draw,
    BlackWins,
}

impl Outcome {
    pub const ALL: [Outcome; 4] = [Outcome::Unknown, Outcome::RedWins, Outcome::Draw, Outcome::BlackWins];

    pub fn name(self) -> &'static str {
        match self {
            Outcome::Unknown => "Chưa có",
            Outcome::RedWins => "Đỏ thắng",
            Outcome::Draw => "Hoà",
            Outcome::BlackWins => "Đen thắng",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Outcome::Unknown => "*",
            Outcome::RedWins => "1-0",
            Outcome::Draw => "1/2-1/2",
            Outcome::BlackWins => "0-1",
        }
    }

    fn from_code(s: &str) -> Outcome {
        match s.trim() {
            "1-0" => Outcome::RedWins,
            "1/2-1/2" | "½-½" | "0.5-0.5" => Outcome::Draw,
            "0-1" => Outcome::BlackWins,
            _ => Outcome::Unknown,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameInfo {
    /// Ngày thi đấu, dạng tự do (mặc định dd/mm/yyyy).
    pub date: String,
    /// Giờ thi đấu, dạng tự do (mặc định hh:mm).
    pub time: String,
    pub event: String,
    pub round: String,
    pub site: String,
    pub red: String,
    pub black: String,
    pub result: Outcome,
    /// Ghi chú, có thể nhiều dòng.
    pub notes: String,
}

/// Các khoá một dòng, theo thứ tự ghi vào file.
const KEYS: [&str; 7] = ["Date", "Time", "Event", "Round", "Site", "Red", "Black"];

impl GameInfo {
    pub fn is_empty(&self) -> bool {
        *self == GameInfo::default()
    }

    fn field_mut(&mut self, key: &str) -> Option<&mut String> {
        Some(match key {
            "date" => &mut self.date,
            "time" => &mut self.time,
            "event" => &mut self.event,
            "round" => &mut self.round,
            "site" => &mut self.site,
            "red" => &mut self.red,
            "black" => &mut self.black,
            _ => return None,
        })
    }

    fn field(&self, key: &str) -> &str {
        match key {
            "Date" => &self.date,
            "Time" => &self.time,
            "Event" => &self.event,
            "Round" => &self.round,
            "Site" => &self.site,
            "Red" => &self.red,
            "Black" => &self.black,
            _ => "",
        }
    }

    /// Điền ngày giờ hiện tại (theo giờ máy).
    pub fn fill_now(&mut self) {
        let now = chrono::Local::now();
        self.date = now.format("%d/%m/%Y").to_string();
        self.time = now.format("%H:%M").to_string();
    }

    /// Các dòng biên bản để ghi vào file (bỏ qua mục trống).
    pub fn to_header(&self) -> String {
        let mut out = String::new();
        for key in KEYS {
            // Giá trị một dòng: thay xuống dòng bằng dấu cách.
            let value = self.field(key).split_whitespace().collect::<Vec<_>>().join(" ");
            if !value.is_empty() {
                out.push_str(&format!("{key}: {value}\n"));
            }
        }
        if self.result != Outcome::Unknown {
            out.push_str(&format!("Result: {}\n", self.result.code()));
        }
        for line in self.notes.trim_end().lines() {
            out.push_str(&format!("Note: {}\n", line.trim_end()));
        }
        out
    }

    /// Tách các dòng biên bản khỏi nội dung file. Trả về biên bản và phần còn lại
    /// (FEN, Moves, chú thích) để đọc ván cờ như cũ.
    pub fn extract(text: &str) -> (GameInfo, String) {
        let mut info = GameInfo::default();
        let mut notes = Vec::new();
        let mut rest = String::new();
        for raw in text.lines() {
            let line = raw.trim();
            let parsed = line.split_once(':').and_then(|(k, v)| {
                let key = k.trim().to_ascii_lowercase();
                // Ghi chú giữ nguyên thụt lề (chỉ bỏ một dấu cách sau dấu hai chấm).
                let value = v.strip_prefix(' ').unwrap_or(v);
                match key.as_str() {
                    "note" => {
                        notes.push(value.trim_end().to_string());
                        Some(())
                    }
                    "result" => {
                        info.result = Outcome::from_code(value);
                        Some(())
                    }
                    _ => info.field_mut(&key).map(|f| *f = value.trim().to_string()),
                }
            });
            if parsed.is_none() {
                rest.push_str(raw);
                rest.push('\n');
            }
        }
        info.notes = notes.join("\n");
        (info, rest)
    }

    /// Ghép biên bản vào nội dung ván cờ (sau dòng chú thích đầu tiên, nếu có).
    pub fn compose(&self, game_text: &str) -> String {
        let header = self.to_header();
        match game_text.split_once('\n') {
            Some((first, rest)) if first.starts_with('#') => format!("{first}\n{header}{rest}"),
            _ => format!("{header}{game_text}"),
        }
    }

    /// Một dòng tóm tắt, ví dụ "A (Đỏ) – B (Đen) · Giải X · 20/12/2026".
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.red.trim().is_empty() || !self.black.trim().is_empty() {
            let name = |s: &str| if s.trim().is_empty() { "?".to_string() } else { s.trim().to_string() };
            parts.push(format!("{} (Đỏ) – {} (Đen)", name(&self.red), name(&self.black)));
        }
        if !self.event.trim().is_empty() {
            let mut e = self.event.trim().to_string();
            if !self.round.trim().is_empty() {
                e.push_str(&format!(", vòng {}", self.round.trim()));
            }
            parts.push(e);
        }
        let when = format!("{} {}", self.date.trim(), self.time.trim());
        if !when.trim().is_empty() {
            parts.push(when.trim().to_string());
        }
        if self.result != Outcome::Unknown {
            parts.push(self.result.name().to_string());
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    fn sample() -> GameInfo {
        GameInfo {
            date: "20/12/2026".into(),
            time: "07:47".into(),
            event: "Giải Cà Mau mở rộng".into(),
            round: "3".into(),
            site: "Nhà văn hoá".into(),
            red: "Nguyễn Văn A".into(),
            black: "Trần Văn B".into(),
            result: Outcome::RedWins,
            notes: "Đỏ chủ động.\n  Đen sai ở nước 12: mất xe.\n\nHết.".into(),
        }
    }

    #[test]
    fn round_trip_with_game() {
        let mut game = Game::default();
        for m in ["h2e2", "h9g7"] {
            assert!(game.play(crate::game::Move::from_uci(m).unwrap()));
        }
        let info = sample();
        let text = info.compose(&game.to_save_text());
        assert!(text.starts_with("# Ván cờ tướng"));
        assert!(text.contains("Red: Nguyễn Văn A\n"));
        assert!(text.contains("Result: 1-0\n"));
        assert!(text.find("Note:").unwrap() < text.find("FEN:").unwrap());

        let (back, rest) = GameInfo::extract(&text);
        assert_eq!(back, info);
        let loaded = Game::from_save_text(&rest).unwrap();
        assert_eq!(loaded.uci_moves(), game.uci_moves());
    }

    #[test]
    fn old_files_and_empty_info() {
        // File cũ không có biên bản vẫn đọc được.
        let old = "# Ván cờ tướng (co_tuong)\nFEN: rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w - - 0 1\nMoves: h2e2\n";
        let (info, rest) = GameInfo::extract(old);
        assert!(info.is_empty());
        assert_eq!(rest, old);
        // Biên bản trống thì file giống hệt cũ.
        assert_eq!(GameInfo::default().compose(old), old);
    }

    #[test]
    fn single_line_fields_and_summary() {
        let mut info = GameInfo { red: "A\nB".into(), ..Default::default() };
        assert_eq!(info.to_header(), "Red: A B\n");
        assert_eq!(info.summary(), "A\nB (Đỏ) – ? (Đen)");
        info = sample();
        assert_eq!(
            info.summary(),
            "Nguyễn Văn A (Đỏ) – Trần Văn B (Đen) · Giải Cà Mau mở rộng, vòng 3 · 20/12/2026 07:47 · Đỏ thắng"
        );
        let mut now = GameInfo::default();
        now.fill_now();
        assert_eq!(now.date.len(), 10);
        assert_eq!(now.time.len(), 5);
    }
}
