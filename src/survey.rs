//! Duyệt toàn bộ nước đi của thế cờ hiện tại bằng engine.
//!
//! Ba lượt nối tiếp nhau:
//! 1. **Lượt nông**: mỗi nước hợp lệ được tìm riêng tới `shallow_depth` (mặc định 10)
//!    bằng `go depth N searchmoves <nước>`, lưu lại điểm.
//! 2. **Lượt sâu**: duyệt lại mọi nước tới `deep_depth` (mặc định 20), theo thứ tự
//!    điểm lượt nông từ tốt đến kém, để các nước triển vọng có kết quả trước.
//! 3. **Nước tốt nhất**: phân tích tiếp nước tốt nhất của lượt sâu ở độ sâu cao hơn
//!    (`go infinite searchmoves <nước>`), chạy đến khi người dùng dừng.
//!
//! Mọi điểm lưu ở đây tính theo góc nhìn bên đang đi (bên sẽ đi các nước này).

use crate::engine::{Info, Limit, Score};
use crate::game::{Game, Move, Side};

pub const DEFAULT_SHALLOW: u32 = 10;
pub const DEFAULT_DEEP: u32 = 20;
/// Độ sâu tối đa ở lượt 3 với engine không in `info` dần (phải tăng từng nấc).
const MAX_BEST_DEPTH: u32 = 64;

pub struct Entry {
    pub mv: Move,
    pub uci: String,
    /// Ký hiệu quốc tế, ví dụ `C2=5`.
    pub notation: String,
    pub shallow: Option<Score>,
    pub deep: Option<Score>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Shallow,
    Deep,
    Best,
}

/// Kết quả mới nhất khi phân tích sâu nước tốt nhất.
pub struct BestLine {
    pub depth: u32,
    pub score: Score,
    /// Biến chính theo ký hiệu Việt Nam (bắt đầu bằng chính nước tốt nhất).
    pub pv: Vec<String>,
}

pub struct Survey {
    /// Thế cờ được duyệt (FEN xuất phát + các nước UCI), giống `App::search_key`.
    pub key: Vec<String>,
    pub turn: Side,
    pub shallow_depth: u32,
    pub deep_depth: u32,
    pub entries: Vec<Entry>,
    pub phase: Phase,
    /// Thứ tự duyệt (chỉ số trong `entries`) của lượt hiện tại.
    queue: Vec<usize>,
    /// Số nước đã xong trong lượt hiện tại.
    done: usize,
    /// Nước tốt nhất sau lượt sâu (chỉ số trong `entries`).
    pub best: Option<usize>,
    pub best_line: Option<BestLine>,
    best_depth_done: u32,
    /// `false` khi người dùng bấm Dừng.
    pub running: bool,
}

/// Khoá sắp xếp: lớn hơn là tốt hơn cho bên đang đi.
pub fn score_key(score: Option<Score>) -> i64 {
    const MATE: i64 = 1_000_000;
    match score {
        None => i64::MIN,
        Some(Score::Cp(v)) => v as i64,
        // Chiếu bí càng sớm càng tốt; bị chiếu bí càng muộn càng đỡ.
        Some(Score::Mate(n)) if n > 0 => MATE - n as i64,
        Some(Score::Mate(n)) => -MATE - n as i64,
    }
}

impl Survey {
    pub fn new(game: &Game, key: Vec<String>, shallow_depth: u32, deep_depth: u32) -> Survey {
        let entries: Vec<Entry> = game
            .all_legal_moves()
            .into_iter()
            .map(|mv| Entry {
                mv,
                uci: mv.to_uci(),
                notation: game.board.notation(mv),
                shallow: None,
                deep: None,
            })
            .collect();
        let queue = (0..entries.len()).collect();
        Survey {
            key,
            turn: game.turn,
            shallow_depth,
            deep_depth: deep_depth.max(shallow_depth),
            entries,
            phase: Phase::Shallow,
            queue,
            done: 0,
            best: None,
            best_line: None,
            best_depth_done: 0,
            running: true,
        }
    }

    /// Lượt tìm tiếp theo cần chạy: (nước cho `searchmoves`, giới hạn).
    /// `progressive`: engine có in `info` dần trong lúc tìm hay không.
    pub fn next_job(&self, progressive: bool) -> Option<(String, Limit)> {
        if !self.running {
            return None;
        }
        match self.phase {
            Phase::Shallow | Phase::Deep => {
                let depth = if self.phase == Phase::Shallow { self.shallow_depth } else { self.deep_depth };
                let &i = self.queue.get(self.done)?;
                Some((self.entries[i].uci.clone(), Limit::Depth(depth)))
            }
            Phase::Best => {
                let i = self.best?;
                let limit = if progressive {
                    Limit::Infinite
                } else {
                    let next = self.best_depth_done.max(self.deep_depth) + 1;
                    if next > MAX_BEST_DEPTH {
                        return None;
                    }
                    Limit::Depth(next)
                };
                Some((self.entries[i].uci.clone(), limit))
            }
        }
    }

    /// Ghi kết quả khi một lượt tìm kết thúc bình thường (không bị `stop`).
    /// `info` là dòng `info` cuối cùng của lượt đó.
    pub fn record(&mut self, target: &str, limit: Limit, info: Option<&Info>, game: &Game) {
        match self.phase {
            Phase::Shallow | Phase::Deep => {
                let Some(&i) = self.queue.get(self.done) else { return };
                if self.entries[i].uci != target {
                    return;
                }
                let score = info.map(|x| x.score);
                if self.phase == Phase::Shallow {
                    self.entries[i].shallow = score;
                } else {
                    self.entries[i].deep = score;
                }
                self.done += 1;
                if self.done == self.queue.len() {
                    self.next_phase();
                }
            }
            Phase::Best => {
                if let (Limit::Depth(d), Some(info)) = (limit, info) {
                    self.best_depth_done = d;
                    self.update_best_line(info, game);
                }
            }
        }
    }

    /// Cập nhật trong lúc phân tích nước tốt nhất (engine in `info` dần).
    pub fn live(&mut self, target: &str, info: &Info, game: &Game) {
        if self.phase == Phase::Best && self.best.is_some_and(|i| self.entries[i].uci == target) {
            self.update_best_line(info, game);
        }
    }

    fn update_best_line(&mut self, info: &Info, game: &Game) {
        // Bỏ dòng nông hơn kết quả đang có (ví dụ lúc engine mới bắt đầu lại).
        if self.best_line.as_ref().is_some_and(|b| info.depth < b.depth) {
            return;
        }
        self.best_line = Some(BestLine {
            depth: info.depth,
            score: info.score,
            pv: game.pv_notation(&info.pv),
        });
    }

    fn next_phase(&mut self) {
        self.done = 0;
        match self.phase {
            Phase::Shallow => {
                self.phase = Phase::Deep;
                self.queue = self.order_by(|e| e.shallow);
            }
            Phase::Deep => {
                self.phase = Phase::Best;
                self.queue.clear();
                self.best = self.order_by(|e| e.deep).first().copied();
                if let Some(i) = self.best {
                    let e = &self.entries[i];
                    if let Some(score) = e.deep {
                        self.best_line = Some(BestLine {
                            depth: self.deep_depth,
                            score,
                            pv: vec![e.notation.clone()],
                        });
                    }
                }
                self.best_depth_done = self.deep_depth;
            }
            Phase::Best => {}
        }
    }

    /// Chỉ số các nước, từ tốt đến kém theo điểm `f`.
    fn order_by(&self, f: impl Fn(&Entry) -> Option<Score>) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.entries.len()).collect();
        idx.sort_by_key(|&i| std::cmp::Reverse(score_key(f(&self.entries[i]))));
        idx
    }

    /// Thứ tự hiển thị: theo điểm lượt sâu khi lượt sâu đã xong, trước đó theo lượt nông.
    pub fn display_order(&self) -> Vec<usize> {
        if self.phase == Phase::Best {
            self.order_by(|e| e.deep)
        } else {
            self.order_by(|e| e.shallow)
        }
    }

    /// Tiến độ lượt hiện tại: (đã xong, tổng).
    pub fn progress(&self) -> (usize, usize) {
        (self.done, self.queue.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(depth: u32, score: Score, pv: &[&str]) -> Info {
        Info { depth, score, pv: pv.iter().map(|s| s.to_string()).collect(), multipv: 1, nps: 0 }
    }

    #[test]
    fn score_ordering() {
        let keys: Vec<i64> = [
            Some(Score::Mate(1)),
            Some(Score::Mate(5)),
            Some(Score::Cp(300)),
            Some(Score::Cp(-50)),
            Some(Score::Mate(-6)),
            Some(Score::Mate(-1)),
            None,
        ]
        .into_iter()
        .map(score_key)
        .collect();
        assert!(keys.windows(2).all(|w| w[0] > w[1]), "{keys:?}");
    }

    #[test]
    fn three_phases() {
        let game = Game::default();
        let mut s = Survey::new(&game, vec![game.start_fen()], 10, 20);
        assert_eq!(s.entries.len(), 44);

        // Lượt nông: điểm tăng dần theo thứ tự nước, nên nước cuối là tốt nhất.
        for k in 0..44 {
            let (mv, limit) = s.next_job(true).unwrap();
            assert_eq!(limit, Limit::Depth(10));
            s.record(&mv, limit, Some(&info(10, Score::Cp(k), &[&mv])), &game);
        }
        assert_eq!(s.phase, Phase::Deep);

        // Lượt sâu bắt đầu từ nước có điểm lượt nông cao nhất.
        let (first, limit) = s.next_job(true).unwrap();
        assert_eq!(first, s.entries[43].uci);
        assert_eq!(limit, Limit::Depth(20));
        // Một lượt bị dừng giữa chừng thì không ghi gì, lượt sau vẫn là nước đó.
        assert_eq!(s.next_job(true).unwrap().0, first);

        let mut best_uci = String::new();
        for k in 0..44 {
            let (mv, limit) = s.next_job(true).unwrap();
            // Cho nước thứ 5 được duyệt có điểm sâu cao nhất.
            let score = if k == 5 { best_uci = mv.clone(); Score::Mate(3) } else { Score::Cp(-k) };
            s.record(&mv, limit, Some(&info(20, score, &[&mv])), &game);
        }
        assert_eq!(s.phase, Phase::Best);
        let best = s.best.unwrap();
        assert_eq!(s.entries[best].uci, best_uci);
        assert_eq!(s.display_order()[0], best);

        // Lượt 3: engine in dần thì go infinite; không thì tăng từng nấc từ 21.
        assert_eq!(s.next_job(true), Some((best_uci.clone(), Limit::Infinite)));
        assert_eq!(s.next_job(false), Some((best_uci.clone(), Limit::Depth(21))));
        s.live(&best_uci, &info(25, Score::Mate(2), &[&best_uci]), &game);
        assert_eq!(s.best_line.as_ref().unwrap().depth, 25);
        s.live(&best_uci, &info(3, Score::Cp(0), &[&best_uci]), &game);
        assert_eq!(s.best_line.as_ref().unwrap().depth, 25, "bỏ dòng nông hơn");

        s.running = false;
        assert_eq!(s.next_job(true), None);
    }

    /// Duyệt thật với engine mặc định: `cargo test --release -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_engine_survey() {
        use crate::engine::{self, Engine, Event, Options};
        let path = engine::find_default_path().expect("không tìm thấy engine");
        let mut e = Engine::start(&path, Options { threads: 2, hash_mb: 64 }, || {}).unwrap();
        let mut game = Game::default();
        game.play(Move::from_uci("h2e2").unwrap()); // Pháo đầu, tới lượt Đen
        let key: Vec<String> =
            std::iter::once(game.start_fen()).chain(game.uci_moves()).collect();
        let mut s = Survey::new(&game, key.clone(), 8, 12);
        let t0 = std::time::Instant::now();
        while s.phase != Phase::Best {
            let (mv, limit) = s.next_job(true).unwrap();
            e.go(&key[0], &key[1..], limit, Some(&mv), 1);
            let mut last = None;
            loop {
                match e.poll() {
                    Some(Event::Info(i)) => last = Some(i),
                    Some(Event::BestMove(b)) => {
                        assert_eq!(b.as_deref(), Some(mv.as_str()), "searchmoves phải giữ đúng nước");
                        break;
                    }
                    Some(Event::Error(err)) => panic!("{err}"),
                    Some(Event::Exited) => panic!("engine thoát"),
                    Some(_) => {}
                    None => std::thread::sleep(std::time::Duration::from_millis(1)),
                }
            }
            s.record(&mv, limit, last.as_ref(), &game);
        }
        println!("2 lượt x {} nước: {:.1}s", s.entries.len(), t0.elapsed().as_secs_f32());
        assert!(s.entries.iter().all(|x| x.shallow.is_some() && x.deep.is_some()));
        for &i in s.display_order().iter().take(5) {
            let x = &s.entries[i];
            println!("{:6} {:?} {:?}", x.notation, x.shallow, x.deep);
        }
        // Lượt 3: go infinite trên nước tốt nhất, nhận info dần rồi dừng.
        let (mv, limit) = s.next_job(true).unwrap();
        assert_eq!(limit, Limit::Infinite);
        e.go(&key[0], &key[1..], limit, Some(&mv), 1);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut stopped = false;
        loop {
            if !stopped && std::time::Instant::now() > until {
                e.stop();
                stopped = true;
            }
            match e.poll() {
                Some(Event::Info(i)) => s.live(&mv, &i, &game),
                Some(Event::BestMove(_)) => break,
                Some(_) => {}
                None => std::thread::sleep(std::time::Duration::from_millis(1)),
            }
        }
        let line = s.best_line.as_ref().unwrap();
        println!("tốt nhất {} độ sâu {} {:?} pv {:?}", s.entries[s.best.unwrap()].notation, line.depth, line.score, line.pv);
        assert!(line.depth > 12);
        assert_eq!(line.pv.first(), Some(&s.entries[s.best.unwrap()].notation));
    }
}
