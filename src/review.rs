//! Chấm điểm ván cờ: cho engine đánh giá thế cờ sau từng nước trong cây nước đi
//! (cả nhánh chính lẫn các nhánh phụ) ở một độ sâu cố định.
//!
//! Mỗi thế cờ được tìm riêng bằng `position ... go depth N`. Điểm lưu theo góc nhìn
//! bên Đỏ, gắn với nút của cây (`None` = thế xuất phát).

use std::collections::{HashMap, VecDeque};

use crate::engine::{Info, Score};
use crate::game::{Game, Side, Status};
use crate::tree::{Folded, MoveTree, NodeId, Token};

pub const DEFAULT_DEPTH: u32 = 10;

/// Kết quả chấm một thế cờ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Điểm theo góc nhìn bên Đỏ.
    Score(Score),
    /// Ván đã kết thúc ở thế này (không cần hỏi engine).
    Won(Side),
}

/// Thế cờ cần engine tìm tiếp theo.
#[derive(Clone, Debug)]
pub struct Job {
    pub node: Option<NodeId>,
    /// FEN thế xuất phát + các nước UCI tới thế này.
    pub key: Vec<String>,
    /// Bên đi ở thế này (điểm engine trả về theo góc nhìn bên này).
    pub turn: Side,
}

pub struct Review {
    pub depth: u32,
    pub marks: HashMap<Option<NodeId>, Mark>,
    queue: VecDeque<Option<NodeId>>,
    job: Option<Job>,
    pub done: usize,
    pub total: usize,
    pub running: bool,
}

/// Đánh giá chất lượng một nước dựa trên số điểm bị mất so với thế trước.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Mất ≥ 3 quân tốt: nước hỏng nặng.
    Blunder,
    /// Mất ≥ 1.2: nước sai.
    Mistake,
    /// Mất ≥ 0.6: nước đáng ngờ.
    Dubious,
}

impl Verdict {
    pub fn symbol(self) -> &'static str {
        match self {
            Verdict::Blunder => "??",
            Verdict::Mistake => "?",
            Verdict::Dubious => "?!",
        }
    }
}

/// Đổi kết quả ra centipawn (theo bên Đỏ), giới hạn ±30 để so sánh được với chiếu bí.
fn as_cp(mark: Mark) -> i32 {
    const CAP: i32 = 3000;
    match mark {
        Mark::Score(Score::Cp(v)) => v.clamp(-CAP, CAP),
        Mark::Score(Score::Mate(n)) if n > 0 => CAP,
        Mark::Score(Score::Mate(_)) => -CAP,
        Mark::Won(Side::Red) => CAP,
        Mark::Won(Side::Black) => -CAP,
    }
}

impl Review {
    pub fn new(depth: u32) -> Review {
        Review {
            depth,
            marks: HashMap::new(),
            queue: VecDeque::new(),
            job: None,
            done: 0,
            total: 0,
            running: false,
        }
    }

    /// Bắt đầu chấm mọi thế cờ trong cây chưa có điểm (theo thứ tự hiển thị của
    /// nhật ký: thế xuất phát, rồi từng dòng). Đổi độ sâu thì chấm lại tất cả.
    pub fn start(&mut self, tree: &MoveTree, offset: usize, depth: u32) {
        if depth != self.depth {
            self.marks.clear();
            self.depth = depth;
        }
        let nodes = std::iter::once(None).chain(tree.rows(offset, &Folded::new()).into_iter().flat_map(|row| {
            row.tokens.into_iter().filter_map(|t| match t {
                Token::Move { id, .. } => Some(Some(id)),
                _ => None,
            })
        }));
        self.queue = nodes.filter(|n| !self.marks.contains_key(n)).collect();
        self.total = self.queue.len();
        self.done = 0;
        self.job = None;
        self.running = !self.queue.is_empty();
    }

    /// Chuẩn bị thế cờ tiếp theo (gọi trước khi hỏi `job`). Các thế đã hết cờ được
    /// chấm luôn; các nút đã bị xoá khỏi cây thì bỏ qua.
    pub fn prepare(&mut self, tree: &MoveTree, game: &Game) {
        if !self.running || self.job.is_some() {
            return;
        }
        while let Some(node) = self.queue.pop_front() {
            if node.is_some_and(|id| !tree.alive(id)) {
                self.total -= 1;
                continue;
            }
            let mut g = Game::from_position(game.start_board.clone(), game.start_turn);
            for id in tree.path(node) {
                g.play(tree.node(id).mv);
            }
            if let Status::Won(side) = g.status {
                self.marks.insert(node, Mark::Won(side));
                self.done += 1;
                continue;
            }
            let key = std::iter::once(g.start_fen()).chain(g.uci_moves()).collect();
            self.job = Some(Job { node, key, turn: g.turn });
            return;
        }
        self.running = false;
    }

    /// Thế cờ đang chờ engine (nếu đang chạy).
    pub fn job(&self) -> Option<&Job> {
        self.job.as_ref().filter(|_| self.running)
    }

    /// Nút đang được chấm.
    pub fn current(&self) -> Option<Option<NodeId>> {
        self.job().map(|j| j.node)
    }

    /// Ghi kết quả khi engine tìm xong thế có khoá `key`. `info` là dòng cuối cùng.
    pub fn record(&mut self, key: &[String], info: Option<&Info>) {
        let Some(job) = self.job.take_if(|j| j.key == key) else { return };
        if let Some(info) = info {
            let red = if job.turn == Side::Red { info.score } else { info.score.negate() };
            self.marks.insert(job.node, Mark::Score(red));
        }
        self.done += 1;
    }

    /// Nước `id` làm bên đi mất bao nhiêu điểm so với thế ngay trước nó.
    /// `mover` là bên đã đi nước đó.
    pub fn verdict(&self, tree: &MoveTree, id: NodeId, mover: Side) -> Option<(Verdict, i32)> {
        let after = as_cp(*self.marks.get(&Some(id))?);
        let before = as_cp(*self.marks.get(&tree.node(id).parent)?);
        let loss = if mover == Side::Red { before - after } else { after - before };
        let verdict = match loss {
            l if l >= 300 => Verdict::Blunder,
            l if l >= 120 => Verdict::Mistake,
            l if l >= 60 => Verdict::Dubious,
            _ => return None,
        };
        Some((verdict, loss))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Move;

    fn info(score: Score) -> Info {
        Info { depth: 10, score, pv: vec![] }
    }

    #[test]
    fn walks_all_branches_and_records() {
        let game = Game::default();
        let mut tree = MoveTree::default();
        let mut add = |p, s: &str| tree.add(p, Move::from_uci(s).unwrap(), s.into(), "");
        let a = add(None, "h2e2");
        let b = add(Some(a), "h9g7");
        let v = add(Some(a), "b9c7"); // nhánh phụ
        let mut r = Review::new(DEFAULT_DEPTH);
        r.start(&tree, 0, 10);
        assert_eq!(r.total, 4); // thế xuất phát + 3 nước

        let mut seen = Vec::new();
        loop {
            r.prepare(&tree, &game);
            let Some(job) = r.job().cloned() else { break };
            seen.push(job.node);
            assert_eq!(job.key.len(), 1 + tree.path(job.node).len());
            // Engine luôn trả +50 cho bên đang đi.
            r.record(&job.key, Some(&info(Score::Cp(50))));
        }
        assert_eq!(seen, vec![None, Some(a), Some(b), Some(v)]);
        assert!(!r.running);
        assert_eq!(r.done, 4);
        // Sau h2e2 tới lượt Đen: +50 cho Đen = -50 cho Đỏ.
        assert_eq!(r.marks[&Some(a)], Mark::Score(Score::Cp(-50)));
        assert_eq!(r.marks[&Some(b)], Mark::Score(Score::Cp(50)));

        // Chấm lại cùng độ sâu: chỉ chấm nước mới.
        let c = tree.add(Some(b), Move::from_uci("h0g2").unwrap(), "h0g2".into(), "");
        r.start(&tree, 0, 10);
        assert_eq!(r.total, 1);
        r.prepare(&tree, &game);
        assert_eq!(r.current(), Some(Some(c)));
        // Kết quả của thế khác thì không ghi.
        r.record(&["x".to_string()], Some(&info(Score::Cp(0))));
        assert_eq!(r.current(), Some(Some(c)));

        // Đổi độ sâu: chấm lại tất cả.
        r.start(&tree, 0, 12);
        assert_eq!(r.total, 5);
        assert!(r.marks.is_empty());
    }

    #[test]
    fn verdicts() {
        let mut tree = MoveTree::default();
        let a = tree.add(None, Move::from_uci("h2e2").unwrap(), "a".into(), "");
        let mut r = Review::new(10);
        r.marks.insert(None, Mark::Score(Score::Cp(30)));
        // Đỏ đi, điểm (theo Đỏ) tụt từ +0.30 xuống -3.00: hỏng nặng.
        r.marks.insert(Some(a), Mark::Score(Score::Cp(-300)));
        assert_eq!(r.verdict(&tree, a, Side::Red), Some((Verdict::Blunder, 330)));
        r.marks.insert(Some(a), Mark::Score(Score::Cp(-60)));
        assert_eq!(r.verdict(&tree, a, Side::Red).map(|v| v.0), Some(Verdict::Dubious));
        r.marks.insert(Some(a), Mark::Score(Score::Cp(25)));
        assert_eq!(r.verdict(&tree, a, Side::Red), None);
        // Đang thắng chắc (chiếu bí sau 5) rồi vẫn chiếu bí (sau 3): không mất gì.
        r.marks.insert(None, Mark::Score(Score::Mate(5)));
        r.marks.insert(Some(a), Mark::Won(Side::Red));
        assert_eq!(r.verdict(&tree, a, Side::Red), None);
    }
}
