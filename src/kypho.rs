//! Kỳ phổ: cây các phương án (nước đi) từ một thế xuất phát, mỗi nước có ghi chú riêng,
//! cùng tên và ghi chú chung của kỳ phổ.
//!
//! Lưu ra file `.kypho` dạng chữ, đọc được bằng trình soạn thảo:
//!
//! ```text
//! # Kỳ phổ cờ tướng (co_tuong)
//! Name: Pháo đầu
//! Note: Ghi chú chung, mỗi dòng một "Note:"
//! FEN: rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w - - 0 1
//! Moves:
//! h2e2 | Pháo đầu | Khai cuộc phổ biến nhất.\nĐỏ chiếm trung lộ.
//!   h9g7 | Bình phong mã
//!     h0g2
//!   b9c7
//! b2e2
//! ```
//!
//! Mỗi dòng sau `Moves:` là một nước dạng UCI, thụt 2 dấu cách cho mỗi cấp; nước con nằm
//! ngay dưới nước cha. Sau nước là ` | tiêu đề | ghi chú` (bỏ được phần trống ở cuối).
//! Trong tiêu đề / ghi chú: xuống dòng viết `\n`, gạch đứng `\|`, gạch chéo `\\`.

use crate::game::{Board, Game, Move, Side};

pub const KYPHO_EXT: &str = "kypho";

pub type KNodeId = usize;

pub struct KNode {
    pub mv: Move,
    /// Ký hiệu quốc tế (kèm `*`, `'`, `"`), ví dụ `C2=5`.
    pub notation: String,
    /// Tiêu đề ngắn, luôn hiện trên dòng của nước đi.
    pub title: String,
    /// Ghi chú dài (nhiều dòng), hiện khi bấm vào tiêu đề.
    pub note: String,
    /// Đang tick để vẽ mũi tên trên bàn cờ. Chỉ nhớ trong lúc app chạy, không ghi vào file.
    pub arrow: bool,
    pub parent: Option<KNodeId>,
    pub children: Vec<KNodeId>,
}

/// Kết quả nhập một dãy nước vào kỳ phổ.
pub struct Merge {
    /// Số nước đầu của dãy nằm trước thế xuất phát của kỳ phổ (bị bỏ qua).
    pub offset: usize,
    /// Nút kỳ phổ ứng với từng nước của dãy, kể từ nước thứ `offset`.
    pub nodes: Vec<KNodeId>,
    /// Số nước mới được thêm vào.
    pub added: usize,
}

pub struct Kypho {
    pub name: String,
    pub notes: String,
    pub start_board: Board,
    pub start_turn: Side,
    nodes: Vec<KNode>,
    roots: Vec<KNodeId>,
    /// Thế đang xem (`None` = thế xuất phát).
    pub cursor: Option<KNodeId>,
    /// Có thay đổi chưa lưu.
    pub dirty: bool,
}

impl Kypho {
    pub fn new(start_board: Board, start_turn: Side) -> Kypho {
        Kypho {
            name: String::new(),
            notes: String::new(),
            start_board,
            start_turn,
            nodes: Vec::new(),
            roots: Vec::new(),
            cursor: None,
            dirty: false,
        }
    }

    pub fn node(&self, id: KNodeId) -> &KNode {
        &self.nodes[id]
    }

    pub fn node_mut(&mut self, id: KNodeId) -> &mut KNode {
        &mut self.nodes[id]
    }

    /// Các phương án đi tiếp từ `at`.
    pub fn children(&self, at: Option<KNodeId>) -> &[KNodeId] {
        match at {
            Some(id) => &self.nodes[id].children,
            None => &self.roots,
        }
    }

    fn children_mut(&mut self, at: Option<KNodeId>) -> &mut Vec<KNodeId> {
        match at {
            Some(id) => &mut self.nodes[id].children,
            None => &mut self.roots,
        }
    }

    /// Các nút từ nước đầu tiên tới `at` (kể cả `at`).
    pub fn path(&self, at: Option<KNodeId>) -> Vec<KNodeId> {
        let mut out = Vec::new();
        let mut cur = at;
        while let Some(id) = cur {
            out.push(id);
            cur = self.nodes[id].parent;
        }
        out.reverse();
        out
    }

    /// Ván cờ đi từ thế xuất phát tới sau nước `at`.
    pub fn game_at(&self, at: Option<KNodeId>) -> Game {
        let mut g = Game::from_position(self.start_board.clone(), self.start_turn);
        for id in self.path(at) {
            g.replay(self.nodes[id].mv);
        }
        g
    }

    /// FEN của thế cờ sau nước `at`.
    pub fn fen_at(&self, at: Option<KNodeId>) -> String {
        self.game_at(at).fen()
    }

    /// Thêm phương án `mv` sau `parent` (nước phải hợp lệ ở thế đó). Nước đã có thì
    /// dùng lại nút cũ. Trả `None` nếu nước không hợp lệ.
    pub fn add(&mut self, parent: Option<KNodeId>, mv: Move) -> Option<KNodeId> {
        if let Some(&id) = self.children(parent).iter().find(|&&c| self.nodes[c].mv == mv) {
            return Some(id);
        }
        let mut g = self.game_at(parent);
        let notation = g.board.notation(mv);
        if !g.replay(mv) {
            return None;
        }
        let suffix = g.history.last().map_or("", |r| r.suffix());
        let id = self.nodes.len();
        self.nodes.push(KNode {
            mv,
            notation: format!("{notation}{suffix}"),
            title: String::new(),
            note: String::new(),
            arrow: false,
            parent,
            children: Vec::new(),
        });
        self.children_mut(parent).push(id);
        self.dirty = true;
        Some(id)
    }

    /// Số nước mà sau đó dãy nước tới đúng thế xuất phát của kỳ phổ.
    pub fn offset_of(&self, start_board: &Board, start_turn: Side, moves: &[Move]) -> Option<usize> {
        let (mut board, mut turn) = (start_board.clone(), start_turn);
        for i in 0..=moves.len() {
            if board == self.start_board && turn == self.start_turn {
                return Some(i);
            }
            board.apply(*moves.get(i)?);
            turn = turn.opponent();
        }
        None
    }

    /// Dãy nước hợp lệ này dẫn tới thế nào của kỳ phổ (`Some(None)` là thế xuất phát);
    /// `None` nếu kỳ phổ không có.
    pub fn locate(&self, start_board: &Board, start_turn: Side, moves: &[Move]) -> Option<Option<KNodeId>> {
        let offset = self.offset_of(start_board, start_turn, moves)?;
        let mut at = None;
        for mv in &moves[offset..] {
            at = Some(*self.children(at).iter().find(|&&c| self.nodes[c].mv == *mv)?);
        }
        Some(at)
    }

    /// Nhập một dãy nước đi (bắt đầu từ thế `start_board`, `start_turn`) vào kỳ phổ: nước
    /// đã có thì giữ, nước mới thành phương án mới. Dãy nước phải đi qua thế xuất phát của
    /// kỳ phổ (thường là ngay từ đầu); kỳ phổ còn trống thì lấy luôn thế xuất phát của dãy.
    /// Trả `None` nếu dãy nước không đi qua thế xuất phát của kỳ phổ.
    pub fn merge_line(&mut self, start_board: &Board, start_turn: Side, moves: &[Move]) -> Option<Merge> {
        let offset = match self.offset_of(start_board, start_turn, moves) {
            Some(o) => o,
            None if self.roots.is_empty() => {
                self.start_board = start_board.clone();
                self.start_turn = start_turn;
                self.cursor = None;
                self.dirty = true;
                0
            }
            None => return None,
        };
        let mut merge = Merge { offset, nodes: Vec::new(), added: 0 };
        let mut cur = None;
        for &mv in &moves[offset..] {
            let existed = self.children(cur).iter().any(|&c| self.nodes[c].mv == mv);
            let Some(id) = self.add(cur, mv) else { break };
            if !existed {
                merge.added += 1;
            }
            merge.nodes.push(id);
            cur = Some(id);
        }
        Some(merge)
    }

    /// Xoá phương án `id` cùng mọi nước sau nó.
    pub fn delete(&mut self, id: KNodeId) {
        let parent = self.nodes[id].parent;
        self.children_mut(parent).retain(|&c| c != id);
        // Con trỏ đang ở trong nhánh bị xoá thì lùi về nước cha.
        let mut cur = self.cursor;
        while let Some(c) = cur {
            if c == id {
                self.cursor = parent;
                break;
            }
            cur = self.nodes[c].parent;
        }
        self.dirty = true;
    }

    /// Đổi chỗ phương án `id` với phương án đứng trước nó (`up`) hoặc sau nó.
    pub fn shift(&mut self, id: KNodeId, up: bool) {
        let parent = self.nodes[id].parent;
        let list = self.children_mut(parent);
        let Some(i) = list.iter().position(|&c| c == id) else { return };
        let j = if up { i.checked_sub(1) } else { Some(i + 1).filter(|&j| j < list.len()) };
        if let Some(j) = j {
            list.swap(i, j);
            self.dirty = true;
        }
    }

    /// Ghi ra chữ (định dạng ở đầu file này).
    pub fn to_text(&self) -> String {
        let mut out = String::from("# Kỳ phổ cờ tướng (co_tuong)\n");
        let name = self.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if !name.is_empty() {
            out.push_str(&format!("Name: {name}\n"));
        }
        for line in self.notes.trim_end().lines() {
            out.push_str(&format!("Note: {}\n", line.trim_end()));
        }
        out.push_str(&format!("FEN: {}\n", self.start_board.to_fen(self.start_turn)));
        out.push_str("Moves:\n");
        let mut stack: Vec<(KNodeId, usize)> = self.roots.iter().rev().map(|&r| (r, 0)).collect();
        while let Some((id, depth)) = stack.pop() {
            let n = &self.nodes[id];
            out.push_str(&"  ".repeat(depth));
            out.push_str(&n.mv.to_uci());
            let (title, note) = (n.title.trim(), n.note.trim_end());
            if !title.is_empty() || !note.is_empty() {
                out.push_str(" | ");
                out.push_str(&escape(title));
            }
            if !note.is_empty() {
                out.push_str(" | ");
                out.push_str(&escape(note));
            }
            out.push('\n');
            stack.extend(n.children.iter().rev().map(|&c| (c, depth + 1)));
        }
        out
    }

    /// Đọc từ chữ. Nước không hợp lệ hoặc thụt lề sai thì báo lỗi kèm số dòng.
    pub fn from_text(text: &str) -> Result<Kypho, String> {
        let mut name = String::new();
        let mut notes = Vec::new();
        let mut fen = None;
        let mut lines = text.lines().enumerate();
        for (_, raw) in lines.by_ref() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == "Moves:" {
                break;
            }
            match line.split_once(':') {
                Some(("Name", v)) => name = v.trim().to_string(),
                Some(("Note", v)) => notes.push(v.strip_prefix(' ').unwrap_or(v).trim_end().to_string()),
                Some(("FEN", v)) => fen = Some(v.trim().to_string()),
                _ => return Err(format!("dòng không hiểu được: {line}")),
            }
        }
        let fen = fen.ok_or("thiếu dòng FEN")?;
        let (board, turn) = Board::from_fen(&fen)?;
        let mut k = Kypho::new(board, turn);
        k.name = name;
        k.notes = notes.join("\n");
        // `parents[d]` = nút gần nhất ở cấp d.
        let mut parents: Vec<KNodeId> = Vec::new();
        for (i, raw) in lines {
            if raw.trim().is_empty() {
                continue;
            }
            let indent = raw.len() - raw.trim_start_matches(' ').len();
            if indent % 2 != 0 || indent / 2 > parents.len() {
                return Err(format!("dòng {}: thụt lề không đúng", i + 1));
            }
            let depth = indent / 2;
            parents.truncate(depth);
            let mut fields = split_fields(raw.trim()).into_iter();
            let uci = fields.next().unwrap_or_default();
            let uci = uci.trim();
            let title = fields.next().map(|t| t.trim().to_string()).unwrap_or_default();
            let note = fields.next().unwrap_or_default();
            let mv = Move::from_uci(uci).ok_or_else(|| format!("dòng {}: nước '{uci}' không hợp lệ", i + 1))?;
            let parent = parents.last().copied();
            let id = k
                .add(parent, mv)
                .ok_or_else(|| format!("dòng {}: nước '{uci}' không đi được ở thế này", i + 1))?;
            k.nodes[id].title = title;
            k.nodes[id].note = note;
            parents.push(id);
        }
        k.dirty = false;
        Ok(k)
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('|', "\\|").replace('\n', "\\n")
}

/// Tách một dòng thành các phần ngăn bởi `|` (không tính `\|`), bỏ một dấu cách
/// quanh dấu ngăn, và giải mã `\n`, `\|`, `\\`.
fn split_fields(s: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => fields.last_mut().unwrap().push('\n'),
                Some(other) => fields.last_mut().unwrap().push(other),
                None => fields.last_mut().unwrap().push('\\'),
            },
            '|' => fields.push(String::new()),
            _ => fields.last_mut().unwrap().push(c),
        }
    }
    let last = fields.len() - 1;
    for (i, f) in fields.iter_mut().enumerate() {
        if i > 0 && f.starts_with(' ') {
            f.remove(0);
        }
        if i < last && f.ends_with(' ') {
            f.pop();
        }
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(s: &str) -> Move {
        Move::from_uci(s).unwrap()
    }

    fn sample() -> Kypho {
        let mut k = Kypho::new(Board::initial(), Side::Red);
        k.name = "Pháo đầu".into();
        k.notes = "Ghi chú chung\n  dòng hai".into();
        let a = k.add(None, m("h2e2")).unwrap();
        k.node_mut(a).title = "Pháo đầu | trung pháo".into();
        k.node_mut(a).note = "Phổ biến\nnhất \\ cổ điển\n\n  thụt lề".into();
        let b = k.add(Some(a), m("h9g7")).unwrap();
        k.node_mut(b).title = "Bình phong mã".into();
        let c = k.add(Some(a), m("h7e7")).unwrap();
        k.node_mut(c).note = "Chỉ có ghi chú, không có tiêu đề".into();
        k.add(Some(b), m("h0g2")).unwrap();
        k.add(None, m("b2e2")).unwrap();
        k
    }

    #[test]
    fn build_and_navigate() {
        let mut k = sample();
        assert_eq!(k.children(None).len(), 2);
        let a = k.children(None)[0];
        assert_eq!(k.node(a).notation, "C2=5");
        // Thêm lại nước đã có thì không tạo trùng.
        assert_eq!(k.add(None, m("h2e2")), Some(a));
        // Nước không hợp lệ.
        assert_eq!(k.add(None, m("a0a5")), None);
        let b = k.children(Some(a))[0];
        assert_eq!(k.node(b).notation, "n8+7");
        assert_eq!(k.path(Some(b)), vec![a, b]);
        assert_eq!(k.game_at(Some(b)).history.len(), 2);
        assert_eq!(k.fen_at(Some(b)).split_whitespace().nth(1), Some("w"));

        k.cursor = Some(k.children(Some(b))[0]);
        k.delete(b);
        assert_eq!(k.cursor, Some(a), "đang xem trong nhánh bị xoá thì lùi về nước cha");
        assert_eq!(k.children(Some(a)).len(), 1);

        let c = k.children(None)[1];
        k.shift(c, true);
        assert_eq!(k.children(None)[0], c);
        k.shift(c, true); // đã ở đầu: không đổi
        assert_eq!(k.children(None)[0], c);
    }

    #[test]
    fn text_round_trip() {
        let k = sample();
        let text = k.to_text();
        assert!(text.contains("Name: Pháo đầu\n"));
        assert!(
            text.contains("\nh2e2 | Pháo đầu \\| trung pháo | Phổ biến\\nnhất \\\\ cổ điển\\n\\n  thụt lề\n"),
            "{text}"
        );
        assert!(text.contains("\n  h9g7 | Bình phong mã\n    h0g2\n  h7e7 |  | Chỉ có ghi chú"), "{text}");
        let back = Kypho::from_text(&text).unwrap();
        assert_eq!(back.to_text(), text);
        assert_eq!(back.name, k.name);
        assert_eq!(back.notes, k.notes);
        let a = back.children(None)[0];
        assert_eq!(back.node(a).title, "Pháo đầu | trung pháo");
        assert_eq!(back.node(a).note, "Phổ biến\nnhất \\ cổ điển\n\n  thụt lề");
        let c = back.children(Some(a))[1];
        assert_eq!((back.node(c).title.as_str(), back.node(c).note.as_str()), ("", "Chỉ có ghi chú, không có tiêu đề"));
        // File cũ chỉ có một phần sau nước: coi là tiêu đề.
        let old = Kypho::from_text(&format!("{}\nMoves:\nh2e2 | Pháo đầu\n", text.lines().find(|l| l.starts_with("FEN:")).unwrap())).unwrap();
        let o = old.children(None)[0];
        assert_eq!((old.node(o).title.as_str(), old.node(o).note.as_str()), ("Pháo đầu", ""));
        assert!(!back.dirty);
    }

    #[test]
    fn merge_lines() {
        let line = |s: &[&str]| s.iter().map(|u| m(u)).collect::<Vec<_>>();
        let mut k = sample();
        let before = k.children(None).len();
        // Ván đã đi: Pháo đầu, Bình phong mã (đã có), rồi một nước mới.
        let r = k.merge_line(&Board::initial(), Side::Red, &line(&["h2e2", "h9g7", "b0c2"])).unwrap();
        assert_eq!((r.offset, r.added, r.nodes.len()), (0, 1, 3));
        assert_eq!(k.children(None).len(), before);
        let b = k.children(Some(k.children(None)[0]))[0];
        assert_eq!(k.children(Some(b)).len(), 2, "h0g2 cũ và b0c2 mới");
        // Nhập lại y hệt: không thêm gì.
        assert_eq!(k.merge_line(&Board::initial(), Side::Red, &line(&["h2e2", "h9g7", "b0c2"])).unwrap().added, 0);

        // Kỳ phổ soạn từ thế giữa ván: chỉ nhập phần sau thế đó.
        let mut g = Game::default();
        g.play(m("h2e2"));
        let mut mid = Kypho::new(g.board.clone(), g.turn);
        let r = mid.merge_line(&Board::initial(), Side::Red, &line(&["h2e2", "h9g7", "h0g2"])).unwrap();
        assert_eq!((r.offset, r.added), (1, 2));
        assert_eq!(mid.node(mid.children(None)[0]).notation, "n8+7");

        // Kỳ phổ đã có nước nhưng ván không đi qua thế xuất phát của nó: không nhập.
        assert!(mid.merge_line(&Board::initial(), Side::Red, &line(&["b2e2"])).is_none());
        // Kỳ phổ trống thì lấy luôn thế xuất phát của ván.
        let mut empty = Kypho::new(g.board.clone(), g.turn);
        assert_eq!(empty.merge_line(&Board::initial(), Side::Red, &line(&["b2e2"])).unwrap().added, 1);
        assert!(empty.start_board == Board::initial());
    }

    #[test]
    fn bad_files() {
        let head = "FEN: rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w - - 0 1\nMoves:\n";
        assert!(Kypho::from_text("Moves:\nh2e2\n").err().unwrap().contains("FEN"));
        assert!(Kypho::from_text(&format!("{head}    h2e2\n")).err().unwrap().contains("thụt lề"));
        assert!(Kypho::from_text(&format!("{head}a0a5\n")).err().unwrap().contains("không đi được"));
        assert!(Kypho::from_text(&format!("{head}zz\n")).err().unwrap().contains("không hợp lệ"));
        // Kỳ phổ trống vẫn hợp lệ.
        assert_eq!(Kypho::from_text(head).unwrap().children(None).len(), 0);
    }

    #[test]
    fn locate_follows_the_board() {
        let m = |u: &str| Move::from_uci(u).unwrap();
        let start = Board::initial();
        let mut k = Kypho::new(start.clone(), Side::Red);
        let a = k.add(None, m("h2e2")).unwrap();
        let b = k.add(Some(a), m("h9g7")).unwrap();
        let find = |k: &Kypho, moves: &[&str]| k.locate(&start, Side::Red, &moves.iter().map(|u| m(u)).collect::<Vec<_>>());
        assert_eq!(find(&k, &[]), Some(None));
        assert_eq!(find(&k, &["h2e2", "h9g7"]), Some(Some(b)));
        assert_eq!(find(&k, &["b2e2"]), None);
        // Kỳ phổ bắt đầu từ giữa ván.
        let at = k.game_at(Some(a));
        let mut mid = Kypho::new(at.board.clone(), at.turn);
        let c = mid.add(None, m("h9g7")).unwrap();
        assert_eq!(find(&mid, &["h2e2"]), Some(None));
        assert_eq!(find(&mid, &["h2e2", "h9g7"]), Some(Some(c)));
        assert_eq!(find(&mid, &[]), None);
    }
}
