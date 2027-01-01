//! Luật cờ tướng: bàn cờ, quân cờ, nước đi hợp lệ, chiếu tướng và ký hiệu nước đi.
//!
//! Toạ độ: `(cột, hàng)`, cột 0..=8 từ trái sang phải, hàng 0..=9 từ trên xuống.
//! Bên Đen ở phía trên (hàng 0..=4), bên Đỏ ở phía dưới (hàng 5..=9).

use crate::rules::{self, DrawReason, Ruling, Step, Violation};

pub const COLS: i32 = 9;
pub const ROWS: i32 = 10;

pub type Pos = (i32, i32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Red,
    Black,
}

impl Side {
    pub fn opponent(self) -> Side {
        match self {
            Side::Red => Side::Black,
            Side::Black => Side::Red,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Side::Red => "Đỏ",
            Side::Black => "Đen",
        }
    }

    /// Ô `pos` đã sang bên kia sông (với quân của bên này).
    pub fn crossed_river(self, pos: Pos) -> bool {
        !on_own_half(self, pos)
    }

    /// Hướng "tiến" theo trục hàng.
    fn forward(self) -> i32 {
        match self {
            Side::Red => -1,
            Side::Black => 1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    General,
    Advisor,
    Elephant,
    Horse,
    Chariot,
    Cannon,
    Soldier,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Piece {
    pub side: Side,
    pub kind: Kind,
}

impl Piece {
    /// Chữ Hán truyền thống, khác nhau giữa hai bên.
    pub fn hanzi(self) -> &'static str {
        use Kind::*;
        match (self.side, self.kind) {
            (Side::Red, General) => "帥",
            (Side::Red, Advisor) => "仕",
            (Side::Red, Elephant) => "相",
            (Side::Red, Horse) => "傌",
            (Side::Red, Chariot) => "俥",
            (Side::Red, Cannon) => "炮",
            (Side::Red, Soldier) => "兵",
            (Side::Black, General) => "將",
            (Side::Black, Advisor) => "士",
            (Side::Black, Elephant) => "象",
            (Side::Black, Horse) => "馬",
            (Side::Black, Chariot) => "車",
            (Side::Black, Cannon) => "砲",
            (Side::Black, Soldier) => "卒",
        }
    }

    /// Ký tự FEN: chữ hoa cho Đỏ, chữ thường cho Đen.
    pub fn fen_char(self) -> char {
        let c = match self.kind {
            Kind::General => 'k',
            Kind::Advisor => 'a',
            Kind::Elephant => 'b',
            Kind::Horse => 'n',
            Kind::Chariot => 'r',
            Kind::Cannon => 'c',
            Kind::Soldier => 'p',
        };
        if self.side == Side::Red { c.to_ascii_uppercase() } else { c }
    }

    /// Đọc ký tự FEN (chấp nhận cả `e`/`h` cho tượng/mã như một số phần mềm khác).
    pub fn from_fen_char(ch: char) -> Option<Piece> {
        let kind = match ch.to_ascii_lowercase() {
            'k' => Kind::General,
            'a' => Kind::Advisor,
            'b' | 'e' => Kind::Elephant,
            'n' | 'h' => Kind::Horse,
            'r' => Kind::Chariot,
            'c' => Kind::Cannon,
            'p' => Kind::Soldier,
            _ => return None,
        };
        let side = if ch.is_ascii_uppercase() { Side::Red } else { Side::Black };
        Some(Piece { side, kind })
    }

    /// Ký hiệu quốc tế dùng trên quân cờ và trong nhật ký nước đi:
    /// K tướng, A sĩ, B tượng, N mã, R xe, C pháo, P chốt. Đỏ viết hoa, Đen viết thường.
    pub fn letter(self) -> &'static str {
        let (red, black) = match self.kind {
            Kind::General => ("K", "k"),
            Kind::Advisor => ("A", "a"),
            Kind::Elephant => ("B", "b"),
            Kind::Horse => ("N", "n"),
            Kind::Chariot => ("R", "r"),
            Kind::Cannon => ("C", "c"),
            Kind::Soldier => ("P", "p"),
        };
        if self.side == Side::Red { red } else { black }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Move {
    pub from: Pos,
    pub to: Pos,
}

impl Move {
    /// Ký hiệu UCI dùng bởi Pikafish: cột `a`..`i` từ trái sang phải (phía Đỏ),
    /// hàng `0`..`9` từ dưới (Đỏ) lên trên (Đen). Ví dụ pháo 2 bình 5: `h2e2`.
    pub fn to_uci(self) -> String {
        let sq = |(c, r): Pos| format!("{}{}", (b'a' + c as u8) as char, ROWS - 1 - r);
        format!("{}{}", sq(self.from), sq(self.to))
    }

    pub fn from_uci(s: &str) -> Option<Move> {
        let b = s.as_bytes();
        if b.len() != 4 {
            return None;
        }
        let sq = |f: u8, r: u8| -> Option<Pos> {
            let pos = (f.wrapping_sub(b'a') as i32, ROWS - 1 - (r.wrapping_sub(b'0') as i32));
            in_bounds(pos).then_some(pos)
        };
        Some(Move {
            from: sq(b[0], b[1])?,
            to: sq(b[2], b[3])?,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Board {
    cells: [[Option<Piece>; COLS as usize]; ROWS as usize],
}

pub fn in_bounds((c, r): Pos) -> bool {
    (0..COLS).contains(&c) && (0..ROWS).contains(&r)
}

fn in_palace(side: Side, (c, r): Pos) -> bool {
    let rows = match side {
        Side::Black => 0..=2,
        Side::Red => 7..=9,
    };
    (3..=5).contains(&c) && rows.contains(&r)
}

fn on_own_half(side: Side, (_, r): Pos) -> bool {
    match side {
        Side::Black => r <= 4,
        Side::Red => r >= 5,
    }
}

impl Board {
    pub fn empty() -> Self {
        Board {
            cells: [[None; COLS as usize]; ROWS as usize],
        }
    }

    pub fn initial() -> Self {
        use Kind::*;
        let mut b = Board::empty();
        let back = [
            Chariot, Horse, Elephant, Advisor, General, Advisor, Elephant, Horse, Chariot,
        ];
        for (side, back_row, cannon_row, soldier_row) in
            [(Side::Black, 0, 2, 3), (Side::Red, 9, 7, 6)]
        {
            for (c, &kind) in back.iter().enumerate() {
                b.set((c as i32, back_row), Some(Piece { side, kind }));
            }
            for c in [1, 7] {
                b.set((c, cannon_row), Some(Piece { side, kind: Cannon }));
            }
            for c in [0, 2, 4, 6, 8] {
                b.set((c, soldier_row), Some(Piece { side, kind: Soldier }));
            }
        }
        b
    }

    pub fn get(&self, (c, r): Pos) -> Option<Piece> {
        if in_bounds((c, r)) {
            self.cells[r as usize][c as usize]
        } else {
            None
        }
    }

    pub fn set(&mut self, (c, r): Pos, p: Option<Piece>) {
        self.cells[r as usize][c as usize] = p;
    }

    pub fn pieces(&self) -> impl Iterator<Item = (Pos, Piece)> + '_ {
        (0..ROWS).flat_map(move |r| {
            (0..COLS).filter_map(move |c| self.get((c, r)).map(|p| ((c, r), p)))
        })
    }

    /// Đi quân (không kiểm tra luật), trả về quân bị ăn nếu có.
    pub fn apply(&mut self, mv: Move) -> Option<Piece> {
        let captured = self.get(mv.to);
        let piece = self.get(mv.from);
        self.set(mv.to, piece);
        self.set(mv.from, None);
        captured
    }

    pub fn find_general(&self, side: Side) -> Option<Pos> {
        self.pieces()
            .find(|(_, p)| p.side == side && p.kind == Kind::General)
            .map(|(pos, _)| pos)
    }

    /// Các ô quân ở `from` có thể tới theo cách đi của nó,
    /// chưa xét việc để tướng mình bị chiếu.
    pub fn pseudo_moves(&self, from: Pos) -> Vec<Pos> {
        let Some(piece) = self.get(from) else {
            return Vec::new();
        };
        let side = piece.side;
        let (c, r) = from;
        let mut out = Vec::new();
        let can_land = |pos: Pos| in_bounds(pos) && self.get(pos).is_none_or(|p| p.side != side);

        const ORTHO: [Pos; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        const DIAG: [Pos; 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

        match piece.kind {
            Kind::General => {
                for (dc, dr) in ORTHO {
                    let to = (c + dc, r + dr);
                    if in_palace(side, to) && can_land(to) {
                        out.push(to);
                    }
                }
            }
            Kind::Advisor => {
                for (dc, dr) in DIAG {
                    let to = (c + dc, r + dr);
                    if in_palace(side, to) && can_land(to) {
                        out.push(to);
                    }
                }
            }
            Kind::Elephant => {
                for (dc, dr) in DIAG {
                    let eye = (c + dc, r + dr);
                    let to = (c + 2 * dc, r + 2 * dr);
                    if in_bounds(to)
                        && on_own_half(side, to)
                        && self.get(eye).is_none()
                        && can_land(to)
                    {
                        out.push(to);
                    }
                }
            }
            Kind::Horse => {
                for (dc, dr) in ORTHO {
                    let leg = (c + dc, r + dr);
                    if !in_bounds(leg) || self.get(leg).is_some() {
                        continue; // bị cản chân mã
                    }
                    // Đi thẳng 1 ô theo (dc, dr) rồi chéo ra hai phía.
                    let sides = if dc == 0 { [(1, 0), (-1, 0)] } else { [(0, 1), (0, -1)] };
                    for (sc, sr) in sides {
                        let to = (c + 2 * dc + sc, r + 2 * dr + sr);
                        if can_land(to) {
                            out.push(to);
                        }
                    }
                }
            }
            Kind::Chariot => {
                for (dc, dr) in ORTHO {
                    let mut to = (c + dc, r + dr);
                    while in_bounds(to) {
                        match self.get(to) {
                            None => out.push(to),
                            Some(p) => {
                                if p.side != side {
                                    out.push(to);
                                }
                                break;
                            }
                        }
                        to = (to.0 + dc, to.1 + dr);
                    }
                }
            }
            Kind::Cannon => {
                for (dc, dr) in ORTHO {
                    let mut to = (c + dc, r + dr);
                    let mut jumped = false;
                    while in_bounds(to) {
                        match (self.get(to), jumped) {
                            (None, false) => out.push(to),
                            (Some(_), false) => jumped = true, // gặp ngòi
                            (None, true) => {}
                            (Some(p), true) => {
                                if p.side != side {
                                    out.push(to);
                                }
                                break;
                            }
                        }
                        to = (to.0 + dc, to.1 + dr);
                    }
                }
            }
            Kind::Soldier => {
                let fwd = (c, r + side.forward());
                if can_land(fwd) {
                    out.push(fwd);
                }
                if !on_own_half(side, from) {
                    for dc in [-1, 1] {
                        let to = (c + dc, r);
                        if can_land(to) {
                            out.push(to);
                        }
                    }
                }
            }
        }
        out
    }

    /// Hai tướng đối mặt nhau trên cùng một cột, không có quân nào ở giữa.
    fn generals_face(&self) -> bool {
        let (Some(red), Some(black)) = (self.find_general(Side::Red), self.find_general(Side::Black))
        else {
            return false;
        };
        red.0 == black.0 && (black.1 + 1..red.1).all(|r| self.get((red.0, r)).is_none())
    }

    pub fn in_check(&self, side: Side) -> bool {
        let Some(general) = self.find_general(side) else {
            return true;
        };
        if self.generals_face() {
            return true;
        }
        self.pieces()
            .filter(|(_, p)| p.side != side)
            .any(|(pos, _)| self.pseudo_moves(pos).contains(&general))
    }

    pub fn legal_moves_from(&self, from: Pos) -> Vec<Pos> {
        self.pseudo_moves(from)
            .into_iter()
            .filter(|&to| self.is_safe(Move { from, to }))
            .collect()
    }

    /// Đi xong nước này thì tướng mình không bị chiếu (hay lộ mặt tướng).
    pub fn is_safe(&self, mv: Move) -> bool {
        let Some(piece) = self.get(mv.from) else {
            return false;
        };
        let mut next = self.clone();
        next.apply(mv);
        !next.in_check(piece.side)
    }

    pub fn has_any_legal_move(&self, side: Side) -> bool {
        self.pieces()
            .filter(|(_, p)| p.side == side)
            .any(|(pos, _)| !self.legal_moves_from(pos).is_empty())
    }

    /// Chuỗi FEN của thế cờ, hàng trên cùng (phía Đen) viết trước.
    pub fn to_fen(&self, turn: Side) -> String {
        let mut rows = Vec::new();
        for r in 0..ROWS {
            let mut row = String::new();
            let mut empty = 0;
            for c in 0..COLS {
                match self.get((c, r)) {
                    Some(p) => {
                        if empty > 0 {
                            row.push_str(&empty.to_string());
                            empty = 0;
                        }
                        row.push(p.fen_char());
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                row.push_str(&empty.to_string());
            }
            rows.push(row);
        }
        let side = if turn == Side::Red { 'w' } else { 'b' };
        format!("{} {side} - - 0 1", rows.join("/"))
    }

    /// Đọc FEN, trả về thế cờ và bên được đi (mặc định Đỏ nếu thiếu).
    pub fn from_fen(fen: &str) -> Result<(Board, Side), String> {
        let mut parts = fen.split_whitespace();
        let placement = parts.next().ok_or("FEN rỗng")?;
        let turn = match parts.next() {
            None | Some("w") | Some("r") => Side::Red,
            Some("b") => Side::Black,
            Some(x) => return Err(format!("Bên đi không hợp lệ: '{x}'")),
        };
        let rows: Vec<&str> = placement.split('/').collect();
        if rows.len() != ROWS as usize {
            return Err(format!("FEN phải có {ROWS} hàng, đang có {}", rows.len()));
        }
        let mut b = Board::empty();
        for (r, row) in rows.iter().enumerate() {
            let mut c = 0;
            for ch in row.chars() {
                if let Some(d) = ch.to_digit(10) {
                    c += d as i32;
                } else {
                    let p = Piece::from_fen_char(ch)
                        .ok_or_else(|| format!("Ký tự lạ '{ch}' ở hàng {}", r + 1))?;
                    if c >= COLS {
                        return Err(format!("Hàng {} quá dài", r + 1));
                    }
                    b.set((c, r as i32), Some(p));
                    c += 1;
                }
            }
            if c != COLS {
                return Err(format!("Hàng {} có {c} cột, cần {COLS}", r + 1));
            }
        }
        Ok((b, turn))
    }

    /// Kiểm tra một thế cờ tự xếp có hợp lệ để chơi tiếp không.
    pub fn validate(&self, turn: Side) -> Result<(), String> {
        for side in [Side::Red, Side::Black] {
            let name = side.name();
            let count = |k: Kind| self.pieces().filter(|(_, p)| p.side == side && p.kind == k).count();
            if count(Kind::General) != 1 {
                return Err(format!("Bên {name} phải có đúng một tướng"));
            }
            for (kind, max, label) in [
                (Kind::Advisor, 2, "sĩ"),
                (Kind::Elephant, 2, "tượng"),
                (Kind::Horse, 2, "mã"),
                (Kind::Chariot, 2, "xe"),
                (Kind::Cannon, 2, "pháo"),
                (Kind::Soldier, 5, "tốt"),
            ] {
                if count(kind) > max {
                    return Err(format!("Bên {name} có quá {max} quân {label}"));
                }
            }
        }
        // Mirror toạ độ của Đen sang phía Đỏ để dùng chung một bảng vị trí.
        let mirror = |side: Side, (c, r): Pos| if side == Side::Red { (c, r) } else { (c, ROWS - 1 - r) };
        const ADVISOR: [Pos; 5] = [(3, 9), (5, 9), (4, 8), (3, 7), (5, 7)];
        const ELEPHANT: [Pos; 7] = [(2, 9), (6, 9), (0, 7), (4, 7), (8, 7), (2, 5), (6, 5)];
        for (pos, p) in self.pieces() {
            let (c, r) = mirror(p.side, pos);
            let ok = match p.kind {
                Kind::General => in_palace(Side::Red, (c, r)),
                Kind::Advisor => ADVISOR.contains(&(c, r)),
                Kind::Elephant => ELEPHANT.contains(&(c, r)),
                // Tốt chưa qua sông chỉ đứng ở cột chẵn, và không thể lùi về sau hàng xuất phát.
                Kind::Soldier => r <= 4 || (r <= 6 && c % 2 == 0),
                _ => true,
            };
            if !ok {
                return Err(format!(
                    "Quân {} của {} đứng ở vị trí không thể có",
                    p.letter(),
                    p.side.name()
                ));
            }
        }
        if self.generals_face() {
            return Err("Hai tướng đang đối mặt nhau".to_string());
        }
        if self.in_check(turn.opponent()) {
            return Err(format!(
                "Bên {} đang bị chiếu mà lại không tới lượt đi",
                turn.opponent().name()
            ));
        }
        Ok(())
    }

    /// Ký hiệu nước đi theo chuẩn quốc tế, ví dụ `C2=5`, `n8+7`, `R1-1`.
    ///
    /// - Quân: K A B N R C P (Đỏ viết hoa, Đen viết thường), rồi cột xuất phát,
    ///   hướng (`+` tiến, `-` lui, `=` ngang) và cột đích (đi ngang, hoặc quân đi
    ///   chéo A/B/N) hay số hàng đi được (K/R/C/P đi thẳng).
    /// - Cột đánh số 1..9 từ phải sang trái theo góc nhìn của bên đi.
    /// - Nhiều quân cùng loại trên một cột: bỏ số cột, thêm dấu phía trước tên quân:
    ///   `+` quân phía trước, `-` quân phía sau, ở giữa đánh số 2, 3, 4 (ví dụ `+n+6`,
    ///   `-R=3`, `2p=2`). Nếu cột khác cũng có quân mang cùng dấu đó thì ghi thêm cột
    ///   xuất phát sau tên quân (ví dụ `+p1+1`, `-p9=8`).
    ///
    /// Phải gọi *trước* khi đi quân.
    pub fn notation(&self, mv: Move) -> String {
        let Some(piece) = self.get(mv.from) else {
            return String::from("?");
        };
        let side = piece.side;
        let file = |c: i32| match side {
            Side::Red => 9 - c,
            Side::Black => c + 1,
        };
        // Các quân cùng loại, cùng bên trên cột `c`, từ phía trước (gần đối phương) ra sau.
        let column = |c: i32| -> Vec<i32> {
            let mut rows: Vec<i32> = self
                .pieces()
                .filter(|&((pc, _), p)| p == piece && pc == c)
                .map(|((_, r), _)| r)
                .collect();
            rows.sort_by_key(|&r| -r * side.forward());
            rows
        };

        let same_col = column(mv.from.0);
        let n = same_col.len();
        let mut out = String::new();
        if n <= 1 {
            out.push_str(piece.letter());
            out.push_str(&file(mv.from.0).to_string());
        } else {
            let idx = same_col.iter().position(|&r| r == mv.from.1).unwrap_or(0);
            let (label, needs) = if idx == 0 {
                ("+".to_string(), 2) // cột khác có ≥ 2 quân thì cũng có quân "+"
            } else if idx == n - 1 {
                ("-".to_string(), 2)
            } else {
                // Quân thứ k (2..4) tính từ trước: cột khác có ≥ k+1 quân thì cũng có "k".
                ((idx + 1).to_string(), idx + 2)
            };
            let ambiguous = (0..COLS).filter(|&c| c != mv.from.0).any(|c| column(c).len() >= needs);
            out.push_str(&label);
            out.push_str(piece.letter());
            if ambiguous {
                out.push_str(&file(mv.from.0).to_string());
            }
        }

        let advance = (mv.to.1 - mv.from.1) * side.forward();
        let straight = matches!(
            piece.kind,
            Kind::General | Kind::Chariot | Kind::Cannon | Kind::Soldier
        );
        let (sym, num) = if advance == 0 {
            ('=', file(mv.to.0))
        } else {
            let sym = if advance > 0 { '+' } else { '-' };
            (sym, if straight { advance.abs() } else { file(mv.to.0) })
        };
        out.push(sym);
        out.push_str(&num.to_string());
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Playing,
    /// Bên này thắng (bên kia bị chiếu bí hoặc hết nước đi).
    Won(Side),
    /// Hoà theo luật (lý do xem `Game::ruling`).
    Draw,
}

pub struct Record {
    pub mv: Move,
    pub notation: String,
    pub captured: Option<Piece>,
    /// Sau nước này bên kia bị chiếu.
    pub check: bool,
    /// Sau nước này bên kia bị chiếu bí: bị chiếu hết, hoặc hết đường đi
    /// (luật cờ tướng tính cả hai là thua).
    pub mate: bool,
    /// Các quân (ô của chúng) mà nước này vừa bắt, xem `rules::chased_by`.
    pub chased: Vec<Pos>,
    /// Thế cờ sau nước này đã xuất hiện mấy lần trong ván, tính cả lần này.
    pub repeats: usize,
    /// Ván kết thúc sau nước này theo luật (hoà, chiếu mãi, bắt mãi).
    pub ruling: Option<Ruling>,
    board_before: Board,
}

/// Ký hiệu thêm sau nước đi: `*` ăn quân, `'` chiếu, `"` chiếu bí (chiếu hết hoặc
/// làm bên kia hết đường đi). Ghép lại: `*'` ăn quân và chiếu, `*"` ăn quân và chiếu bí.
pub fn move_suffix(captured: bool, check: bool, mate: bool) -> &'static str {
    match (captured, mate, check) {
        (true, true, _) => "*\"",
        (true, false, true) => "*'",
        (true, false, false) => "*",
        (false, true, _) => "\"",
        (false, false, true) => "'",
        (false, false, false) => "",
    }
}

impl Record {
    pub fn suffix(&self) -> &'static str {
        move_suffix(self.captured.is_some(), self.check, self.mate)
    }
}

pub struct Game {
    pub board: Board,
    pub turn: Side,
    pub history: Vec<Record>,
    pub status: Status,
    /// Thế cờ lúc bắt đầu ván (thế ban đầu chuẩn hoặc thế tự xếp).
    pub start_board: Board,
    pub start_turn: Side,
    /// Thế xuất phát đã hoà sẵn vì ít quân.
    start_ruling: Option<Ruling>,
}

impl Default for Game {
    fn default() -> Self {
        Game::from_position(Board::initial(), Side::Red)
    }
}

/// Phần mở rộng của file lưu ván cờ.
pub const SAVE_EXT: &str = "cotuong";

impl Game {
    /// Bắt đầu ván từ một thế cờ bất kỳ (nên gọi `Board::validate` trước).
    pub fn from_position(board: Board, turn: Side) -> Game {
        let mut g = Game {
            start_board: board.clone(),
            start_turn: turn,
            start_ruling: None,
            board,
            turn,
            history: Vec::new(),
            status: Status::Playing,
        };
        if g.board.has_any_legal_move(turn) {
            g.start_ruling = rules::material_draw(&g.board).map(Ruling::Draw);
        }
        g.update_status();
        g
    }

    /// Tính lại trạng thái theo nước cuối cùng.
    fn update_status(&mut self) {
        // Trong cờ tướng, hết nước đi (kể cả không bị chiếu) là thua.
        let mate = match self.history.last() {
            Some(rec) => rec.mate,
            None => !self.board.has_any_legal_move(self.turn),
        };
        self.status = match self.ruling() {
            _ if mate => Status::Won(self.turn.opponent()),
            Some(Ruling::Draw(_)) => Status::Draw,
            Some(Ruling::Loses(side, _)) => Status::Won(side.opponent()),
            None => Status::Playing,
        };
    }

    /// Phán quyết theo luật ở thế cờ hiện tại (nếu ván kết thúc vì nó, không kể chiếu bí).
    pub fn ruling(&self) -> Option<Ruling> {
        self.history.last().map_or(self.start_ruling, |r| r.ruling)
    }

    /// Bên đi nước thứ `i` (tính từ 0).
    fn side_of(&self, i: usize) -> Side {
        if i % 2 == 0 { self.start_turn } else { self.start_turn.opponent() }
    }

    /// Xét luật cho thế cờ sau nước vừa đi.
    fn judge_last(&self) -> Option<Ruling> {
        let n = self.history.len();
        let mover = self.turn.opponent();
        let repeats = self.history.last()?.repeats;
        // Đếm số lần phạm liên tục. Phải đang quay lại thế cờ cũ: đuổi mà mỗi lần một thế mới thì không cấm.
        if repeats > 1
            && let Some(v) = self.persistent(rules::MAX_IN_A_ROW, n, mover)
        {
            return Some(Ruling::Loses(mover, v));
        }
        if repeats >= rules::MAX_REPEATS {
            return self.judge_repetition(rules::MAX_REPEATS);
        }
        if self.plies_without_capture() > rules::MAX_QUIET {
            return Some(Ruling::Draw(DrawReason::NoCapture));
        }
        rules::material_draw(&self.board).map(Ruling::Draw)
    }

    /// Lỗi mà `side` phạm trong cả `times` nước gần nhất của mình, xét `end` nước đầu của ván
    /// (nước cuối trong đó phải là của `side`).
    fn persistent(&self, times: usize, end: usize, side: Side) -> Option<Violation> {
        // Xen giữa là các nước đáp lại của đối phương.
        let first = end.checked_sub(2 * times - 1)?;
        rules::persistent(&self.steps(first, end), side)
    }

    fn steps(&self, from: usize, to: usize) -> Vec<Step<'_>> {
        (from..to)
            .map(|i| {
                let r = &self.history[i];
                Step { side: self.side_of(i), mv: r.mv, check: r.check, chased: &r.chased }
            })
            .collect()
    }

    /// Xét luật lặp từ lần xuất hiện thứ `times` tính ngược về trước. Bên phạm luật chỉ bị xử ngay sau
    /// nước của chính mình; đối phương vừa đi thì trả về `None` để họ còn cơ hội đổi nước.
    fn judge_repetition(&self, times: usize) -> Option<Ruling> {
        let seen = self.occurrences();
        let first = seen[seen.len().checked_sub(times)?];
        let ruling = rules::judge(&self.steps(first, self.history.len()));
        (!matches!(ruling, Ruling::Loses(side, _) if side == self.turn)).then_some(ruling)
    }

    /// Những lần thế cờ hiện tại (vị trí quân và bên đi) xuất hiện trong ván, tính bằng số nước đã đi
    /// (0 là thế xuất phát). Phần tử cuối là lần này.
    fn occurrences(&self) -> Vec<usize> {
        let n = self.history.len();
        // `board_before` của nước i là thế cờ sau i nước. Cùng bên đi nên chỉ xét các i cách nhau chẵn nước.
        let mut out: Vec<usize> = (n % 2..n).step_by(2).filter(|&i| self.history[i].board_before == self.board).collect();
        out.push(n);
        out
    }

    /// Ván vừa hoà vì lặp thế cờ: các lần xuất hiện của thế đó, tính bằng số nước đã đi; không thì rỗng.
    pub fn drawn_repeats(&self) -> Vec<usize> {
        match self.history.last() {
            Some(r) if r.repeats >= rules::MAX_REPEATS && matches!(r.ruling, Some(Ruling::Draw(_))) => self.occurrences(),
            _ => Vec::new(),
        }
    }

    /// Lời nhắc khi một bên sắp bị xử vì chiếu mãi, bắt mãi, hoặc thế cờ sắp lặp đủ số lần để hoà.
    pub fn warning(&self) -> Option<String> {
        use rules::{MAX_IN_A_ROW, MAX_REPEATS};
        let last = self.history.last()?;
        if self.status != Status::Playing {
            return None;
        }
        // Đối phương vừa đáp lại, tới lượt bên đang phạm: nhắc trước khi họ đi nước cuối cùng.
        let n = self.history.len();
        if let Some(v) = self.persistent(MAX_IN_A_ROW - 1, n - 1, self.turn)
            && self.persistent(MAX_IN_A_ROW, n - 1, self.turn).is_none()
        {
            return Some(format!(
                "{} đã {} {} lần liên tục. Thêm lần nữa mà lặp lại thế cờ là thua",
                self.turn.name(),
                v.name(),
                MAX_IN_A_ROW - 1
            ));
        }
        if last.repeats != MAX_REPEATS - 1 {
            return None;
        }
        let ruling = self.judge_repetition(MAX_REPEATS - 1)?;
        // Đang đi tiếp trong đoạn lặp thì thế nào cũng là lần áp chót, chỉ báo một lần: nước trước đó (của
        // chính bên này, nếu là lỗi của một bên) đã báo rồi thì thôi.
        let back = if matches!(ruling, Ruling::Draw(_)) { 2 } else { 3 };
        if n.checked_sub(back).is_some_and(|i| self.history[i].repeats >= MAX_REPEATS - 1) {
            return None;
        }
        let outcome = match ruling {
            Ruling::Draw(_) => "hoà".to_string(),
            Ruling::Loses(side, _) => format!("{} thắng", side.opponent().name()),
        };
        let reason = ruling.to_string();
        let reason = reason.split(", lặp lại").next().unwrap_or_default();
        Some(format!("Thế cờ lặp lần {}. Lặp lần nữa thì {outcome}: {reason}", MAX_REPEATS - 1))
    }

    /// Số nước liên tiếp gần nhất (cộng cả hai bên) không có quân nào bị ăn.
    pub fn plies_without_capture(&self) -> usize {
        self.history.iter().rev().take_while(|rec| rec.captured.is_none()).count()
    }

    pub fn start_fen(&self) -> String {
        self.start_board.to_fen(self.start_turn)
    }

    pub fn fen(&self) -> String {
        self.board.to_fen(self.turn)
    }

    /// Nội dung file lưu: FEN thế xuất phát + các nước UCI, kèm nhật ký dễ đọc.
    pub fn to_save_text(&self) -> String {
        let mut out = String::from("# Ván cờ tướng (co_tuong)\n");
        out.push_str(&format!("FEN: {}\n", self.start_fen()));
        out.push_str(&format!("Moves: {}\n", self.uci_moves().join(" ")));
        if !self.history.is_empty() {
            out.push_str("# Nhật ký:");
            for (i, rec) in self.history.iter().enumerate() {
                out.push_str(&format!(" {}. {}", i + 1, rec.notation));
                out.push_str(rec.suffix());
            }
            out.push('\n');
        }
        out
    }

    /// Đọc file lưu. Chấp nhận cả một dòng FEN trơn.
    pub fn from_save_text(text: &str) -> Result<Game, String> {
        let mut fen = None;
        let mut moves = Vec::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let lower = line.to_ascii_lowercase();
            if let Some(v) = lower.strip_prefix("fen:") {
                fen = Some(line[line.len() - v.len()..].trim().to_string());
            } else if let Some(v) = lower.strip_prefix("moves:") {
                moves.extend(v.split_whitespace().map(str::to_string));
            } else if fen.is_none() && line.contains('/') {
                fen = Some(line.to_string());
            } else {
                return Err(format!("Dòng không hiểu được: {line}"));
            }
        }
        let (board, turn) = match fen {
            Some(f) => Board::from_fen(&f)?,
            None => (Board::initial(), Side::Red),
        };
        board.validate(turn)?;
        let mut game = Game::from_position(board, turn);
        for (i, m) in moves.iter().enumerate() {
            let ok = Move::from_uci(m).is_some_and(|mv| game.replay(mv));
            if !ok {
                return Err(format!("Nước thứ {} ({m}) không hợp lệ", i + 1));
            }
        }
        Ok(game)
    }


    pub fn legal_moves_from(&self, from: Pos) -> Vec<Pos> {
        if self.status != Status::Playing {
            return Vec::new();
        }
        match self.board.get(from) {
            Some(p) if p.side == self.turn => self.board.legal_moves_from(from),
            _ => Vec::new(),
        }
    }

    /// Mọi nước hợp lệ của bên đang đi (rỗng nếu ván đã kết thúc).
    pub fn all_legal_moves(&self) -> Vec<Move> {
        if self.status != Status::Playing {
            return Vec::new();
        }
        let froms: Vec<Pos> = self
            .board
            .pieces()
            .filter(|(_, p)| p.side == self.turn)
            .map(|(pos, _)| pos)
            .collect();
        froms
            .into_iter()
            .flat_map(|from| {
                self.board.legal_moves_from(from).into_iter().map(move |to| Move { from, to })
            })
            .collect()
    }

    /// Đi một nước nếu hợp lệ. Trả về `true` nếu đã đi.
    pub fn play(&mut self, mv: Move) -> bool {
        self.status == Status::Playing && self.replay(mv)
    }

    /// Đi lại một nước đã có (ván đã lưu, nhật ký, ván đánh ở nơi khác): nước phải hợp lệ, nhưng không dừng
    /// ở chỗ luật của app đã xử xong ván mà ván kia vẫn đi tiếp.
    pub fn replay(&mut self, mv: Move) -> bool {
        if self.board.get(mv.from).is_none_or(|p| p.side != self.turn)
            || !self.board.legal_moves_from(mv.from).contains(&mv.to)
        {
            return false;
        }
        let notation = self.board.notation(mv);
        let chased = rules::chased_by(&self.board, mv);
        let board_before = self.board.clone();
        let captured = self.board.apply(mv);
        self.turn = self.turn.opponent();
        self.history.push(Record {
            mv,
            notation,
            captured,
            check: self.board.in_check(self.turn),
            // Bên kia không còn nước nào (bị chiếu hết hoặc hết đường đi) là thua.
            mate: !self.board.has_any_legal_move(self.turn),
            chased,
            repeats: 1,
            ruling: None,
            board_before,
        });
        let repeats = self.occurrences().len();
        if let Some(rec) = self.history.last_mut() {
            rec.repeats = repeats;
        }
        let ruling = if self.history.last().is_some_and(|r| r.mate) { None } else { self.judge_last() };
        if let Some(rec) = self.history.last_mut() {
            rec.ruling = ruling;
        }
        self.update_status();
        true
    }

    pub fn undo(&mut self) -> bool {
        let Some(rec) = self.history.pop() else {
            return false;
        };
        self.board = rec.board_before;
        self.turn = self.turn.opponent();
        self.update_status();
        true
    }

    pub fn last_move(&self) -> Option<Move> {
        self.history.last().map(|r| r.mv)
    }

    pub fn in_check(&self) -> bool {
        self.board.in_check(self.turn)
    }

    /// Danh sách nước đã đi theo ký hiệu UCI, để gửi cho engine.
    pub fn uci_moves(&self) -> Vec<String> {
        self.history.iter().map(|r| r.mv.to_uci()).collect()
    }

    /// Đổi một chuỗi nước đi UCI (ví dụ PV của engine) sang ký hiệu Việt Nam,
    /// dừng lại ở nước đầu tiên không hợp lệ.
    pub fn pv_notation(&self, pv: &[String]) -> Vec<String> {
        let mut board = self.board.clone();
        let mut side = self.turn;
        let mut out = Vec::new();
        for s in pv {
            let Some(mv) = Move::from_uci(s) else { break };
            match board.get(mv.from) {
                Some(p) if p.side == side && board.legal_moves_from(mv.from).contains(&mv.to) => {}
                _ => break,
            }
            out.push(board.notation(mv));
            board.apply(mv);
            side = side.opponent();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mv(from: Pos, to: Pos) -> Move {
        Move { from, to }
    }

    #[test]
    fn opening_move_count() {
        // Thế cờ ban đầu có 44 nước đi hợp lệ cho mỗi bên.
        let b = Board::initial();
        let n: usize = b
            .pieces()
            .filter(|(_, p)| p.side == Side::Red)
            .map(|(pos, _)| b.legal_moves_from(pos).len())
            .sum();
        assert_eq!(n, 44);
    }

    #[test]
    fn perft_depth_2_and_3() {
        fn perft(b: &Board, side: Side, depth: u32) -> u64 {
            if depth == 0 {
                return 1;
            }
            let mut total = 0;
            let froms: Vec<Pos> = b
                .pieces()
                .filter(|(_, p)| p.side == side)
                .map(|(pos, _)| pos)
                .collect();
            for from in froms {
                for to in b.legal_moves_from(from) {
                    let mut next = b.clone();
                    next.apply(Move { from, to });
                    total += perft(&next, side.opponent(), depth - 1);
                }
            }
            total
        }
        // Giá trị perft chuẩn của cờ tướng từ thế ban đầu.
        let b = Board::initial();
        assert_eq!(perft(&b, Side::Red, 2), 1920);
        assert_eq!(perft(&b, Side::Red, 3), 79666);
    }

    #[test]
    fn notation_examples() {
        let mut g = Game::default();
        // Pháo 2 bình 5 (pháo bên phải của Đỏ ở cột 7 vào giữa).
        assert_eq!(g.board.notation(mv((7, 7), (4, 7))), "C2=5");
        assert!(g.play(mv((7, 7), (4, 7))));
        // Mã 8 tiến 7 của Đen (mã ở cột 7 theo góc nhìn bên Đen).
        assert_eq!(g.board.notation(mv((7, 0), (6, 2))), "n8+7");
        assert!(g.play(mv((7, 0), (6, 2))));
        // Xe 1 tiến 1 của Đỏ.
        assert_eq!(g.board.notation(mv((8, 9), (8, 8))), "R1+1");
        assert!(g.play(mv((8, 9), (8, 8))));
        // Xe 1 lui 1 của Đen... (xe đen cột 1 là cột a theo góc nhìn bên Đen).
        assert!(g.play(mv((0, 0), (0, 1))));
        assert_eq!(g.board.notation(mv((8, 8), (8, 9))), "R1-1");
    }

    #[test]
    fn capture_check_mate_suffixes() {
        // Tướng đen ở e9, tướng đỏ ở d0; xe đỏ ở i7 sẽ đi lên hàng 9 để chiếu.
        let position = |second_rook: bool, black_rook_on_i9: bool| {
            let mut b = Board::empty();
            let put = |b: &mut Board, side, kind, pos| b.set(pos, Some(Piece { side, kind }));
            put(&mut b, Side::Black, Kind::General, (4, 0));
            put(&mut b, Side::Red, Kind::General, (3, 9));
            put(&mut b, Side::Red, Kind::Chariot, (8, 2));
            if second_rook {
                // Xe thứ hai khoá hàng 8, tướng đen không còn đường chạy.
                put(&mut b, Side::Red, Kind::Chariot, (0, 1));
            }
            if black_rook_on_i9 {
                put(&mut b, Side::Black, Kind::Chariot, (8, 0));
            }
            Game::from_position(b, Side::Red)
        };
        let suffix_after = |mut g: Game| {
            assert!(g.play(mv((8, 2), (8, 0))));
            g.history.last().unwrap().suffix()
        };
        assert_eq!(suffix_after(position(false, false)), "'"); // chiếu
        assert_eq!(suffix_after(position(true, false)), "\""); // chiếu hết
        assert_eq!(suffix_after(position(false, true)), "*'"); // ăn quân và chiếu
        assert_eq!(suffix_after(position(true, true)), "*\""); // ăn quân và chiếu hết

        // Hết đường đi (không bị chiếu) cũng là chiếu bí: tướng đen ở e9 không bị chiếu,
        // nhưng d9 bị xe cột d khoá, f9 đối mặt tướng đỏ, e8 bị xe đỏ vừa lên hàng 8 khoá.
        let mut b = Board::empty();
        let put = |b: &mut Board, side, kind, pos| b.set(pos, Some(Piece { side, kind }));
        put(&mut b, Side::Black, Kind::General, (4, 0));
        put(&mut b, Side::Red, Kind::General, (5, 9));
        put(&mut b, Side::Red, Kind::Chariot, (3, 5));
        put(&mut b, Side::Red, Kind::Chariot, (0, 2));
        let mut g = Game::from_position(b, Side::Red);
        assert!(g.play(mv((0, 2), (0, 1))));
        let rec = g.history.last().unwrap();
        assert!(!rec.check && rec.mate);
        assert_eq!(rec.suffix(), "\"");
        assert_eq!(g.status, Status::Won(Side::Red));

        // Ăn quân không chiếu: pháo 2 ăn mã... (pháo đỏ h2 qua ngòi h7 ăn mã h9).
        let mut g = Game::default();
        assert!(g.play(mv((7, 7), (7, 0))));
        assert_eq!(g.history.last().unwrap().suffix(), "*");
        assert!(g.to_save_text().contains("C2+7*"));
        assert_eq!(move_suffix(false, false, false), "");
    }

    #[test]
    fn repetition() {
        let mut g = Game::default();
        let count = |g: &Game| g.history.last().unwrap().repeats;
        // Hai bên đưa mã ra rồi rút về: thế ban đầu lặp lại.
        let cycle = [mv((7, 9), (6, 7)), mv((7, 0), (6, 2)), mv((6, 7), (7, 9)), mv((6, 2), (7, 0))];
        for m in cycle {
            assert!(g.play(m));
        }
        assert_eq!(count(&g), 2);
        // Thế sau nước đầu của Đỏ đã có một lần; đi lại thì thành 2 (không cần liên tục).
        assert!(g.play(cycle[0]));
        assert_eq!(count(&g), 2);
        for m in &cycle[1..] {
            assert!(g.play(*m));
        }
        assert_eq!(count(&g), 3);
        // Cùng vị trí quân nhưng khác bên đi thì không tính.
        let mut b = Game::from_position(Board::initial(), Side::Black);
        assert!(b.play(mv((7, 0), (6, 2))));
        assert_eq!(count(&b), 1);
        // Chưa ăn quân nào: đếm mọi lượt; có ăn quân thì đếm lại từ đó.
        assert_eq!(g.plies_without_capture(), 8);
        let mut c = Game::default();
        assert!(c.play(mv((7, 7), (7, 0)))); // pháo ăn mã
        assert_eq!(c.plies_without_capture(), 0);
        assert!(c.play(mv((8, 0), (8, 1))));
        assert_eq!(c.plies_without_capture(), 1);
        // Hoà thì không đi tiếp được.
        g.status = Status::Draw;
        assert!(!g.play(cycle[0]));
    }

    #[test]
    fn notation_same_column() {
        let put = |b: &mut Board, side, kind, pos| b.set(pos, Some(Piece { side, kind }));
        let mut b = Board::empty();
        // Hai xe đỏ cùng cột 3 (theo Đỏ): quân trước "+", quân sau "-".
        put(&mut b, Side::Red, Kind::Chariot, (6, 5));
        put(&mut b, Side::Red, Kind::Chariot, (6, 8));
        assert_eq!(b.notation(mv((6, 5), (6, 3))), "+R+2");
        assert_eq!(b.notation(mv((6, 8), (2, 8))), "-R=7");
        // Hai mã đen cùng cột: mã đen tiến về phía hàng 9 nên quân ở hàng 5 là quân trước.
        put(&mut b, Side::Black, Kind::Horse, (3, 2));
        put(&mut b, Side::Black, Kind::Horse, (3, 5));
        assert_eq!(b.notation(mv((3, 5), (4, 7))), "+n+5");
        assert_eq!(b.notation(mv((3, 2), (4, 0))), "-n-5");

        // 3 chốt đen cột 1 và 2 chốt đen cột 9 (theo góc nhìn bên Đen).
        let mut b = Board::empty();
        for r in [5, 6, 7] {
            put(&mut b, Side::Black, Kind::Soldier, (0, r));
        }
        for r in [5, 6] {
            put(&mut b, Side::Black, Kind::Soldier, (8, r));
        }
        // "+" và "-" có ở cả hai cột nên phải ghi thêm cột.
        assert_eq!(b.notation(mv((0, 7), (0, 8))), "+p1+1");
        assert_eq!(b.notation(mv((8, 5), (7, 5))), "-p9=8");
        assert_eq!(b.notation(mv((8, 6), (8, 7))), "+p9+1");
        // Quân giữa "2" chỉ có ở cột 1: không cần ghi cột.
        assert_eq!(b.notation(mv((0, 6), (1, 6))), "2p=2");

        // 5 chốt đỏ cùng một cột: +, 2, 3, 4, -.
        let mut b = Board::empty();
        for r in [2, 3, 4, 5, 6] {
            put(&mut b, Side::Red, Kind::Soldier, (4, r));
        }
        let labels: Vec<String> =
            [2, 3, 4, 5, 6].iter().map(|&r| b.notation(mv((4, r), (3, r)))).collect();
        assert_eq!(labels, ["+P=6", "2P=6", "3P=6", "4P=6", "-P=6"]);
    }

    #[test]
    fn flying_general_is_illegal() {
        let mut b = Board::empty();
        b.set((4, 9), Some(Piece { side: Side::Red, kind: Kind::General }));
        b.set((3, 0), Some(Piece { side: Side::Black, kind: Kind::General }));
        // Tướng đỏ không được bước sang cột 3 vì sẽ đối mặt tướng đen.
        assert!(!b.legal_moves_from((4, 9)).contains(&(3, 9)));
    }

    #[test]
    fn uci_round_trip() {
        // Pháo 2 bình 5 của Đỏ là h2e2, mã 8 tiến 7 của Đen là h9g7.
        assert_eq!(mv((7, 7), (4, 7)).to_uci(), "h2e2");
        assert_eq!(mv((7, 0), (6, 2)).to_uci(), "h9g7");
        assert_eq!(Move::from_uci("h2e2"), Some(mv((7, 7), (4, 7))));
        assert_eq!(Move::from_uci("j0a0"), None);
        assert_eq!(Move::from_uci("h2e"), None);
        let g = Game::default();
        let pv: Vec<String> = ["h2e2", "h9g7", "h0g2"].iter().map(|s| s.to_string()).collect();
        assert_eq!(g.pv_notation(&pv), ["C2=5", "n8+7", "N2+3"]);
    }

    #[test]
    fn fen_round_trip() {
        let start = "rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w - - 0 1";
        assert_eq!(Board::initial().to_fen(Side::Red), start);
        let (b, t) = Board::from_fen(start).unwrap();
        assert!(b == Board::initial() && t == Side::Red);
        assert!(Board::from_fen("9/9 w").is_err());
        assert!(Board::initial().validate(Side::Red).is_ok());
    }

    #[test]
    fn validate_rejects_bad_setups() {
        let general = |side| Some(Piece { side, kind: Kind::General });
        let mut b = Board::empty();
        b.set((4, 9), general(Side::Red));
        b.set((3, 0), general(Side::Black));
        assert!(b.validate(Side::Red).is_ok());
        // Hai tướng cùng cột không có gì chắn.
        let mut face = b.clone();
        face.set((3, 0), None);
        face.set((4, 0), general(Side::Black));
        assert!(face.validate(Side::Red).is_err());
        // Tượng Đỏ qua sông.
        let mut e = b.clone();
        e.set((2, 3), Some(Piece { side: Side::Red, kind: Kind::Elephant }));
        assert!(e.validate(Side::Red).is_err());
        // Đen đang bị xe Đỏ chiếu mà tới lượt Đỏ đi.
        let mut chk = b.clone();
        chk.set((3, 5), Some(Piece { side: Side::Red, kind: Kind::Chariot }));
        assert!(chk.validate(Side::Red).is_err());
        assert!(chk.validate(Side::Black).is_ok());
    }

    #[test]
    fn save_and_load() {
        let mut g = Game::default();
        assert!(g.play(mv((7, 7), (4, 7))));
        assert!(g.play(mv((7, 0), (6, 2))));
        let text = g.to_save_text();
        assert!(text.contains("1. C2=5 2. n8+7"), "{text}");
        let g2 = Game::from_save_text(&text).unwrap();
        assert!(g2.board == g.board && g2.turn == g.turn && g2.history.len() == 2);
        // Thế tự xếp, Đen đi trước.
        let custom = "FEN: 3k5/9/9/9/9/9/9/9/4R4/4K4 b\nMoves: d9d8";
        let g3 = Game::from_save_text(custom).unwrap();
        assert_eq!(g3.start_turn, Side::Black);
        assert_eq!(g3.turn, Side::Red);
        assert!(Game::from_save_text("Moves: h2e2 a0a5").is_err());
    }

    #[test]
    fn undo_restores_board() {
        let mut g = Game::default();
        let start = g.board.clone();
        assert!(g.play(mv((1, 7), (1, 0)))); // pháo ăn mã
        assert!(g.undo());
        assert!(g.board == start);
        assert_eq!(g.turn, Side::Red);
    }
}
