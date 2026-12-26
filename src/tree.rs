//! Cây nước đi: lưu mọi nhánh đã đi trong ván.
//!
//! Mỗi nút là một nước đi. `children[0]` là nước tiếp theo của nhánh chính,
//! các phần tử sau là nhánh phụ. Thế cờ đang xem được xác định bằng một
//! "con trỏ" `Option<NodeId>` (`None` = thế cờ xuất phát).

use crate::game::{Game, Move};
use std::collections::HashSet;

pub type NodeId = usize;

/// Các chỗ rẽ nhánh đang ẩn nhánh phụ, nhận diện bằng nước đứng trước (`None` = thế xuất phát).
pub type Folded = HashSet<Option<NodeId>>;

pub struct Node {
    pub mv: Move,
    /// Ký hiệu quốc tế, ví dụ `C2=5`.
    pub notation: String,
    /// Ký hiệu thêm sau nước đi: `*` ăn quân, `'` chiếu, `"` chiếu hết (xem `game::move_suffix`).
    pub suffix: &'static str,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
}

#[derive(Default)]
pub struct MoveTree {
    nodes: Vec<Node>,
    /// Các nước đầu tiên (con của thế xuất phát).
    roots: Vec<NodeId>,
}

/// Một phần tử trên một dòng nhật ký.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    /// Số thứ tự nước, ví dụ `3.`.
    Number(String),
    /// Ô trống thay cho nước Đỏ (khi dòng bắt đầu bằng nước Đen).
    Gap,
    Move { id: NodeId, red: bool },
    /// Nút hiện / ẩn `count` nhánh phụ thay cho nước `instead`, rẽ ra sau nước `at`.
    Toggle { at: Option<NodeId>, instead: NodeId, count: usize, folded: bool },
}

/// Một dòng trong nhật ký: một cặp nước (Đỏ, Đen), hoặc một nút hiện / ẩn nhánh phụ.
/// Nhánh phụ có cùng bố cục với nhánh chính, thụt lề theo độ lồng.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub indent: usize,
    /// Dòng đầu tiên của một nhánh phụ.
    pub variation_start: bool,
    pub tokens: Vec<Token>,
}

impl MoveTree {
    /// Cây chỉ có một nhánh, lấy từ các nước đã đi của `game`.
    /// Trả về cây và con trỏ ở nước cuối.
    pub fn from_game(game: &Game) -> (MoveTree, Option<NodeId>) {
        let mut tree = MoveTree::default();
        let mut cursor = None;
        for rec in &game.history {
            cursor = Some(tree.add(cursor, rec.mv, rec.notation.clone(), rec.suffix()));
        }
        (tree, cursor)
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    /// Các nước có thể đi tiếp từ `at` (đã từng đi), nhánh chính trước.
    pub fn children(&self, at: Option<NodeId>) -> &[NodeId] {
        match at {
            Some(id) => &self.nodes[id].children,
            None => &self.roots,
        }
    }

    fn children_mut(&mut self, at: Option<NodeId>) -> &mut Vec<NodeId> {
        match at {
            Some(id) => &mut self.nodes[id].children,
            None => &mut self.roots,
        }
    }

    /// `at` là cuối một nhánh (chưa có nước nào đi tiếp).
    pub fn is_leaf(&self, at: Option<NodeId>) -> bool {
        self.children(at).is_empty()
    }

    /// Thêm nước `mv` sau `parent`. Nếu nước đó đã có thì dùng lại nút cũ;
    /// nếu `parent` đã có nước khác đi tiếp thì nước mới thành nhánh phụ.
    pub fn add(&mut self, parent: Option<NodeId>, mv: Move, notation: String, suffix: &'static str) -> NodeId {
        if let Some(&id) = self.children(parent).iter().find(|&&c| self.nodes[c].mv == mv) {
            return id;
        }
        let id = self.nodes.len();
        self.nodes.push(Node { mv, notation, suffix, parent, children: Vec::new() });
        self.children_mut(parent).push(id);
        id
    }

    /// Các nút từ nước đầu tiên tới `at` (kể cả `at`).
    pub fn path(&self, at: Option<NodeId>) -> Vec<NodeId> {
        let mut path = Vec::new();
        let mut cur = at;
        while let Some(id) = cur {
            path.push(id);
            cur = self.nodes[id].parent;
        }
        path.reverse();
        path
    }

    /// Số nước từ thế xuất phát tới `id`.
    pub fn depth(&self, id: NodeId) -> usize {
        let mut d = 1;
        let mut cur = self.nodes[id].parent;
        while let Some(p) = cur {
            d += 1;
            cur = self.nodes[p].parent;
        }
        d
    }

    /// Đi theo nhánh chính (`children[0]`) từ `at` tới cuối.
    pub fn line_end(&self, at: Option<NodeId>) -> Option<NodeId> {
        let mut cur = at;
        while let Some(&next) = self.children(cur).first() {
            cur = Some(next);
        }
        cur
    }

    /// `ancestor` nằm trên đường từ thế xuất phát tới `at` (hoặc chính là `at`).
    pub fn contains(&self, ancestor: NodeId, at: Option<NodeId>) -> bool {
        let mut cur = at;
        while let Some(id) = cur {
            if id == ancestor {
                return true;
            }
            cur = self.nodes[id].parent;
        }
        false
    }

    /// Nút còn nằm trong cây (chưa bị xoá cùng một nhánh).
    pub fn alive(&self, id: NodeId) -> bool {
        let mut cur = id;
        loop {
            let parent = self.nodes[cur].parent;
            if !self.children(parent).contains(&cur) {
                return false;
            }
            match parent {
                Some(p) => cur = p,
                None => return true,
            }
        }
    }

    /// Nút này là nước đi tiếp chính của nút cha.
    pub fn is_main_child(&self, id: NodeId) -> bool {
        self.children(self.nodes[id].parent).first() == Some(&id)
    }

    /// Xoá nước `id` cùng mọi nước sau nó. (Nút vẫn nằm trong bộ nhớ nhưng không
    /// còn ai trỏ tới.)
    pub fn delete(&mut self, id: NodeId) {
        let parent = self.nodes[id].parent;
        self.children_mut(parent).retain(|&c| c != id);
    }

    /// Đưa nhánh chứa `id` lên làm nhánh chính ở mọi cấp phía trên nó.
    pub fn promote(&mut self, id: NodeId) {
        let mut cur = Some(id);
        while let Some(n) = cur {
            let parent = self.nodes[n].parent;
            let siblings = self.children_mut(parent);
            if let Some(pos) = siblings.iter().position(|&c| c == n) {
                let n = siblings.remove(pos);
                siblings.insert(0, n);
            }
            cur = parent;
        }
    }

    /// Mọi chỗ có nhánh phụ (nước đứng trước chỗ rẽ), kể cả bên trong các nhánh phụ.
    pub fn branch_points(&self) -> Vec<Option<NodeId>> {
        let mut out = Vec::new();
        let mut stack = vec![None];
        while let Some(at) = stack.pop() {
            let children = self.children(at);
            if children.len() > 1 {
                out.push(at);
            }
            stack.extend(children.iter().map(|&c| Some(c)));
        }
        out
    }

    /// Bố cục các dòng nhật ký. Nhánh phụ đặt ngay dưới dòng có nước mà nó thay thế, sau một
    /// dòng nút hiện / ẩn; chỗ rẽ nằm trong `folded` thì chỉ còn dòng nút.
    /// `offset` = 1 nếu thế xuất phát cho Đen đi trước.
    pub fn rows(&self, offset: usize, folded: &Folded) -> Vec<Row> {
        let mut rows = Vec::new();
        if let Some(&first) = self.roots.first() {
            self.line(first, 0, offset, folded, &mut rows);
        }
        rows
    }

    fn line(&self, first: NodeId, indent: usize, offset: usize, folded: &Folded, rows: &mut Vec<Row>) {
        let mut variation_start = indent > 0;
        let mut ply = self.depth(first) - 1 + offset;
        let mut tokens = Vec::new();
        // Các nước trên dòng này có nhánh phụ thay thế.
        let mut branched = Vec::new();
        let mut cur = Some(first);
        while let Some(n) = cur {
            let red = ply % 2 == 0;
            if tokens.is_empty() {
                tokens.push(Token::Number(format!("{}.", ply / 2 + 1)));
                if !red {
                    tokens.push(Token::Gap);
                }
            }
            tokens.push(Token::Move { id: n, red });
            let siblings = self.children(self.nodes[n].parent);
            if siblings.first() == Some(&n) && siblings.len() > 1 {
                branched.push(n);
            }
            cur = self.nodes[n].children.first().copied();
            ply += 1;
            if red && cur.is_some() {
                continue; // chờ nước Đen cho đủ cặp
            }
            rows.push(Row { indent, variation_start, tokens: std::mem::take(&mut tokens) });
            variation_start = false;
            for instead in branched.drain(..) {
                let at = self.nodes[instead].parent;
                let others = &self.children(at)[1..];
                let is_folded = folded.contains(&at);
                let toggle = Token::Toggle { at, instead, count: others.len(), folded: is_folded };
                rows.push(Row { indent, variation_start: false, tokens: vec![toggle] });
                if !is_folded {
                    for &alt in others {
                        self.line(alt, indent + 1, offset, folded, rows);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(s: &str) -> Move {
        Move::from_uci(s).unwrap()
    }

    fn add(t: &mut MoveTree, parent: Option<NodeId>, uci: &str) -> NodeId {
        t.add(parent, m(uci), uci.to_string(), "")
    }

    /// Viết các dòng thành chuỗi để dễ so sánh.
    fn render(t: &MoveTree, offset: usize) -> Vec<String> {
        render_folded(t, offset, &Folded::new())
    }

    fn render_folded(t: &MoveTree, offset: usize, folded: &Folded) -> Vec<String> {
        t.rows(offset, folded)
            .iter()
            .map(|r| {
                let mut s = "  ".repeat(r.indent);
                if r.variation_start {
                    s.push_str("> ");
                }
                let parts: Vec<String> = r
                    .tokens
                    .iter()
                    .map(|tk| match tk {
                        Token::Number(n) => n.clone(),
                        Token::Gap => "_".to_string(),
                        Token::Move { id, .. } => t.node(*id).notation.clone(),
                        Token::Toggle { instead, count, folded, .. } => {
                            format!("[{} {count} thay {}]", if *folded { "+" } else { "-" }, t.node(*instead).notation)
                        }
                    })
                    .collect();
                s + &parts.join(" ")
            })
            .collect()
    }

    #[test]
    fn branches_and_layout() {
        let mut t = MoveTree::default();
        let a = add(&mut t, None, "h2e2");
        let b = add(&mut t, Some(a), "h9g7");
        let c = add(&mut t, Some(b), "h0g2");
        let _d = add(&mut t, Some(c), "i9h9");
        // Đi lại nước giống hệt thì không tạo nhánh.
        assert_eq!(add(&mut t, Some(a), "h9g7"), b);
        // Nhánh phụ cho nước thứ 2 của Đen, và một nhánh cho nước đầu của Đỏ.
        let v = add(&mut t, Some(a), "b9c7");
        let v2 = add(&mut t, Some(v), "b0c2");
        let r = add(&mut t, None, "b2e2");
        assert!(!t.is_leaf(Some(a)));
        assert!(t.is_leaf(Some(v2)));
        assert_eq!(t.path(Some(v2)), vec![a, v, v2]);
        assert_eq!(t.line_end(None), Some(_d));
        assert_eq!(t.line_end(Some(v)), Some(v2));
        assert!(t.contains(a, Some(v2)) && !t.contains(b, Some(v2)));

        assert_eq!(
            render(&t, 0),
            vec![
                "1. h2e2 h9g7",
                "[- 1 thay h2e2]",
                "  > 1. b2e2",
                "[- 1 thay h9g7]",
                "  > 1. _ b9c7",
                "  2. b0c2",
                "2. h0g2 i9h9",
            ]
        );
        assert_eq!(
            render_folded(&t, 0, &Folded::from([None, Some(a)])),
            vec!["1. h2e2 h9g7", "[+ 1 thay h2e2]", "[+ 1 thay h9g7]", "2. h0g2 i9h9"]
        );

        // Đưa nhánh b9c7 lên làm chính.
        t.promote(v2);
        assert!(t.is_main_child(v) && t.is_main_child(v2));
        assert_eq!(t.line_end(None), Some(v2));
        assert!(!t.is_main_child(r));

        // Xoá nhánh h9g7 (gồm cả các nước sau nó).
        t.delete(b);
        assert_eq!(t.children(Some(a)), &[v]);
        assert_eq!(render(&t, 0), vec!["1. h2e2 b9c7", "[- 1 thay h2e2]", "  > 1. b2e2", "2. b0c2"]);
    }

    #[test]
    fn nested_variations() {
        let mut t = MoveTree::default();
        let mut main = None;
        for u in ["h2e2", "h9g7", "h0g2", "i9h9"] {
            main = Some(add(&mut t, main, u));
        }
        let a = t.children(None)[0];
        // Nhánh phụ 4 nước, bên trong lại có nhánh phụ ở nước Đen thứ hai của nó.
        let v = add(&mut t, Some(a), "b9c7");
        let v2 = add(&mut t, Some(v), "b0c2");
        let v3 = add(&mut t, Some(v2), "a9b9");
        add(&mut t, Some(v3), "a0b0");
        let n = add(&mut t, Some(v2), "c6c5");
        add(&mut t, Some(n), "a0a1");
        add(&mut t, Some(a), "h7e7");
        assert_eq!(
            render(&t, 0),
            vec![
                "1. h2e2 h9g7",
                "[- 2 thay h9g7]",
                "  > 1. _ b9c7",
                "  2. b0c2 a9b9",
                "  [- 1 thay a9b9]",
                "    > 2. _ c6c5",
                "    3. a0a1",
                "  3. a0b0",
                "  > 1. _ h7e7",
                "2. h0g2 i9h9",
            ]
        );
        let mut points = t.branch_points();
        points.sort();
        assert_eq!(points, vec![Some(a), Some(v2)]);
        // Ẩn nhánh ngoài thì nhánh lồng bên trong cũng ẩn theo.
        assert_eq!(render_folded(&t, 0, &Folded::from([Some(a)])).len(), 3);
    }

    #[test]
    fn black_to_move_first_and_from_game() {
        let mut t = MoveTree::default();
        let a = add(&mut t, None, "h7e7");
        add(&mut t, Some(a), "h2e2");
        assert_eq!(render(&t, 1), vec!["1. _ h7e7", "2. h2e2"]);

        let mut g = Game::default();
        for s in ["h2e2", "h9g7", "h0g2"] {
            assert!(g.play(m(s)));
        }
        let (t, cursor) = MoveTree::from_game(&g);
        assert_eq!(t.path(cursor).len(), 3);
        assert_eq!(t.node(cursor.unwrap()).notation, "N2+3");
    }
}
