//! Gợi ý: vài phương án tốt nhất của thế cờ đang xem, lấy từ lượt phân tích của engine.

use crate::engine::{Info, Score};
use crate::game::{Game, Move, Side};

/// Số phương án nhiều nhất.
pub const MAX_LINES: u32 = 3;
/// Số nước ghi ra của mỗi phương án.
const MAX_MOVES: usize = 14;

pub struct Line {
    /// Điểm theo góc nhìn bên Đỏ.
    pub score: Score,
    /// Nước đầu tiên, để vẽ mũi tên.
    pub mv: Move,
    /// Các nước của phương án, ghi bằng ký hiệu nhật ký.
    pub words: Vec<String>,
}

pub struct Analysis {
    /// Thế cờ được phân tích (xem `App::search_key`).
    pub key: Vec<String>,
    pub depth: u32,
    pub nps: u64,
    /// Xếp từ tốt nhất.
    pub lines: Vec<Line>,
    /// Số phương án đã xin engine.
    wanted: usize,
    /// Các dòng của độ sâu đang đến dở. Chỉ đưa ra khi đủ cả loạt, để không lẫn hai độ sâu
    /// (khi đó một nước có thể hiện hai lần).
    batch: Vec<Info>,
}

impl Analysis {
    pub fn new(key: Vec<String>, wanted: u32) -> Analysis {
        Analysis { key, depth: 0, nps: 0, lines: Vec::new(), wanted: wanted as usize, batch: Vec::new() }
    }

    /// Bắt đầu một lượt tìm khác ở cùng thế cờ, vẫn giữ kết quả cũ tới khi có kết quả mới.
    pub fn restart(&mut self, wanted: u32) {
        self.wanted = wanted as usize;
        self.batch.clear();
    }

    /// `game` đang ở thế cờ được phân tích.
    pub fn add(&mut self, info: Info, game: &Game) {
        if info.multipv == 1 {
            self.flush(game); // thế có ít nước hơn số phương án đã xin
        }
        self.batch.push(info);
        if self.batch.len() >= self.wanted {
            self.flush(game);
        }
    }

    pub fn flush(&mut self, game: &Game) {
        let batch = std::mem::take(&mut self.batch);
        let Some(first) = batch.first() else { return };
        self.depth = first.depth;
        self.nps = first.nps;
        self.lines = batch
            .iter()
            .filter_map(|info| {
                Some(Line {
                    score: if game.turn == Side::Red { info.score } else { info.score.negate() },
                    mv: info.pv.first().and_then(|m| Move::from_uci(m))?,
                    words: game.pv_notation(&info.pv[..info.pv.len().min(MAX_MOVES)]),
                })
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(depth: u32, multipv: u32, cp: i32, mv: &str) -> Info {
        Info { depth, score: Score::Cp(cp), pv: vec![mv.into()], multipv, nps: 1000 }
    }

    #[test]
    fn whole_batches_only() {
        let mut game = Game::default();
        game.play(Move::from_uci("h2e2").unwrap()); // tới lượt Đen
        let mut a = Analysis::new(Vec::new(), 2);
        a.add(info(5, 1, 30, "h9g7"), &game);
        assert!(a.lines.is_empty());
        a.add(info(5, 2, 10, "b9c7"), &game);
        let shown = |a: &Analysis| a.lines.iter().map(|l| (l.words[0].clone(), l.score)).collect::<Vec<_>>();
        // Điểm đổi sang góc nhìn bên Đỏ.
        let five = vec![("n8+7".to_string(), Score::Cp(-30)), ("n2+3".to_string(), Score::Cp(-10))];
        assert_eq!(shown(&a), five);
        // Dòng đầu của độ sâu 6 chưa thay kết quả cũ.
        a.add(info(6, 1, 20, "b9c7"), &game);
        assert_eq!((a.depth, shown(&a)), (5, five));
        a.add(info(6, 2, 15, "h9g7"), &game);
        assert_eq!((a.depth, a.lines[0].words[0].as_str()), (6, "n2+3"));
        // Thế chỉ có một nước: loạt sau tới thì đưa ra loạt trước, hết lượt thì đưa ra loạt cuối.
        a.restart(3);
        a.add(info(7, 1, 0, "h9g7"), &game);
        a.add(info(8, 1, 0, "h9g7"), &game);
        assert_eq!((a.depth, a.lines.len()), (7, 1));
        a.flush(&game);
        assert_eq!(a.depth, 8);
    }
}
