//! Luật lặp lại thế cờ và luật hoà vì ít quân, giống app Kotlin (chinese-chess-kotlin, `Rules.kt`).
//!
//! Mỗi nước trong đoạn lặp được xếp vào một trong ba loại:
//! - chiếu;
//! - bắt: doạ ăn một quân (xem [`chased_by`]);
//! - nước được phép: doạ hết, cản, thí quân, đòi đổi, nước thường.
//!
//! Một nước vừa chiếu vừa bắt thì tính là chiếu.
//!
//! Chiếu, hoặc bắt cùng một quân, [`MAX_IN_A_ROW`] lần liên tục là chiếu mãi, bắt mãi: xử thua.
//! Thế cờ xuất hiện lần thứ [`MAX_REPEATS`] mà không bên nào phạm lỗi, hoặc hai bên cùng phạm
//! một lỗi, thì hoà.

use crate::game::{Board, Kind, Move, Pos, Side, COLS, ROWS};
use std::collections::HashSet;
use std::fmt;

/// Chiếu, hoặc bắt cùng một quân, từng này lần liên tục thì thua.
pub const MAX_IN_A_ROW: usize = 7;
/// Thế cờ xuất hiện từng này lần trong ván (không cần liên tục) thì hoà.
pub const MAX_REPEATS: usize = 5;
/// Quá số nước này (cộng cả hai bên) mà không ăn quân thì hoà.
pub const MAX_QUIET: usize = 80;

/// Lỗi bị xử thua khi lặp lại thế cờ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Violation {
    PerpetualCheck,
    PerpetualChase,
}

impl Violation {
    pub fn name(self) -> &'static str {
        match self {
            Violation::PerpetualCheck => "chiếu mãi",
            Violation::PerpetualChase => "bắt mãi",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawReason {
    /// Lặp lại thế cờ mà không bên nào phạm lỗi.
    Repetition,
    /// Một bên lúc chiếu lúc bắt.
    CheckAndChase,
    /// Một bên lần lượt đuổi nhiều quân.
    ManyVictims,
    BothViolate(Violation),
    NoCapture,
    NoAttackers,
    NotEnough,
    StuckPawns,
}

impl fmt::Display for DrawReason {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            DrawReason::Repetition => write!(f, "thế cờ lặp lại {MAX_REPEATS} lần"),
            DrawReason::CheckAndChase => write!(f, "một chiếu một bắt, lặp lại {MAX_REPEATS} lần"),
            DrawReason::ManyVictims => write!(f, "đuổi bắt nhiều quân, lặp lại {MAX_REPEATS} lần"),
            DrawReason::BothViolate(v) => write!(f, "hai bên cùng {}", v.name()),
            DrawReason::NoCapture => write!(f, "quá {MAX_QUIET} nước không ăn quân"),
            DrawReason::NoAttackers => f.write_str("hai bên không còn quân tấn công"),
            DrawReason::NotEnough => f.write_str("không đủ quân để thắng"),
            DrawReason::StuckPawns => f.write_str("chỉ còn chốt lụt"),
        }
    }
}

/// Phán quyết theo luật (không kể chiếu bí).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruling {
    Draw(DrawReason),
    /// Bên này phạm luật nên bị xử thua.
    Loses(Side, Violation),
}

impl fmt::Display for Ruling {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Ruling::Draw(reason) => reason.fmt(f),
            Ruling::Loses(side, v) => write!(f, "{} {}", side.name(), v.name()),
        }
    }
}

/// Một nước trong đoạn lặp.
pub struct Step<'a> {
    pub side: Side,
    pub mv: Move,
    pub check: bool,
    /// Ô của các quân đang bị bắt, tính sau khi đi.
    pub chased: &'a [Pos],
}

/// Lỗi của `side` nếu trong đoạn này nước nào của bên đó cũng phạm và đó là bên đáng bị xử.
pub fn persistent(steps: &[Step], side: Side) -> Option<Violation> {
    use Violation::*;
    let own = violation(steps, side)?;
    match violation(steps, side.opponent()) {
        None => Some(own),
        // Bắt mãi gặp chiếu mãi thì bên chiếu mới là bên thua; hai bên cùng lỗi thì hoà.
        Some(PerpetualChase) if own == PerpetualCheck => Some(own),
        Some(_) => None,
    }
}

/// Phán quyết cho đoạn từ một lần xuất hiện trước của thế cờ tới lần này.
pub fn judge(steps: &[Step]) -> Ruling {
    match (violation(steps, Side::Red), violation(steps, Side::Black)) {
        (Some(a), Some(b)) if a == b => Ruling::Draw(DrawReason::BothViolate(a)),
        (Some(Violation::PerpetualCheck), _) => Ruling::Loses(Side::Red, Violation::PerpetualCheck),
        (Some(v), None) => Ruling::Loses(Side::Red, v),
        (_, Some(v)) => Ruling::Loses(Side::Black, v),
        (None, None) => Ruling::Draw(draw_reason(steps)),
    }
}

fn violation(steps: &[Step], side: Side) -> Option<Violation> {
    let mut own = steps.iter().filter(|s| s.side == side).peekable();
    own.peek()?;
    if own.all(|s| s.check) {
        return Some(Violation::PerpetualCheck);
    }
    // Có quân nào bị bắt ở mọi nước không?
    let mut victims = victims(steps, side).into_iter();
    let first = victims.next()?;
    let common = victims.fold(first, |a, b| a.into_iter().filter(|v| b.contains(v)).collect());
    (!common.is_empty()).then_some(Violation::PerpetualChase)
}

/// Với từng nước của `side`: các quân bị bắt, gọi tên bằng ô của quân đó ở đầu đoạn lặp
/// (quân bị bắt chạy từ ô này sang ô khác nên phải theo dõi từng quân chứ không so ô).
fn victims(steps: &[Step], side: Side) -> Vec<Vec<Pos>> {
    let mut name = [[None; COLS as usize]; ROWS as usize];
    for r in 0..ROWS {
        for c in 0..COLS {
            name[r as usize][c as usize] = Some((c, r));
        }
    }
    let mut out = Vec::new();
    for step in steps {
        let (from, to) = (step.mv.from, step.mv.to);
        name[to.1 as usize][to.0 as usize] = name[from.1 as usize][from.0 as usize].take();
        if step.side == side {
            out.push(if step.check {
                Vec::new()
            } else {
                step.chased.iter().filter_map(|&(c, r)| name[r as usize][c as usize]).collect()
            });
        }
    }
    out
}

fn draw_reason(steps: &[Step]) -> DrawReason {
    for side in [Side::Red, Side::Black] {
        let own: Vec<&Step> = steps.iter().filter(|s| s.side == side).collect();
        if !own.is_empty() && own.iter().all(|s| s.check || !s.chased.is_empty()) {
            let checks = own.iter().any(|s| s.check);
            return if checks { DrawReason::CheckAndChase } else { DrawReason::ManyVictims };
        }
    }
    DrawReason::Repetition
}

// ---------------------------------------------------------------- Hoà vì không đủ sức thắng

/// Lý do hoà theo số quân còn lại, `None` nếu còn đánh tiếp được. Nguyên tắc: chỉ xử hoà khi với
/// số quân đó, và khi bớt đi bất kỳ quân nào, không thể xếp ra một thế thắng nào.
pub fn material_draw(board: &Board) -> Option<DrawReason> {
    use Kind::*;
    let red = pieces(board, Side::Red);
    let black = pieces(board, Side::Black);
    let either = |a: &[Kind], b: &[Kind]| (within(&red, a) && within(&black, b)) || (within(&red, b) && within(&black, a));
    let mut all = red.iter().chain(&black);
    if !all.clone().any(|k| matches!(k, Chariot | Horse | Cannon | Soldier)) {
        return Some(DrawReason::NoAttackers);
    }
    // Pháo có thêm tượng mà gặp sĩ hoặc gặp pháo thì đã có thế thắng, nên hai nhóm đó phải đúng một quân.
    let lone = |a: Kind, b: Kind| (red == [a] && black == [b]) || (red == [b] && black == [a]);
    if either(&[Cannon, Elephant, Elephant], &[Elephant, Elephant]) || lone(Cannon, Advisor) || lone(Cannon, Cannon) {
        return Some(DrawReason::NotEnough);
    }
    // Chốt lụt chỉ chiếu được tướng ở hàng cuối, mà tướng luôn bước lên được một ô nên không bao giờ bí.
    // Sĩ đứng giữa cung có thể chặn đúng ô đó, nên có sĩ thì chỉ tính khi mỗi bên không quá
    // 1 chốt lụt, 1 sĩ, 2 tượng.
    let few = [Soldier, Advisor, Elephant, Elephant];
    if pawns_are_stuck(board) && (all.all(|k| matches!(k, Soldier | Elephant)) || (within(&red, &few) && within(&black, &few))) {
        return Some(DrawReason::StuckPawns);
    }
    None
}

/// Mọi chốt còn lại đều đã xuống hàng cuối (chốt lụt).
fn pawns_are_stuck(board: &Board) -> bool {
    board
        .pieces()
        .filter(|(_, p)| p.kind == Kind::Soldier)
        .all(|((_, r), p)| r == if p.side == Side::Red { 0 } else { ROWS - 1 })
}

/// Các quân còn lại của một bên, không kể tướng.
fn pieces(board: &Board, side: Side) -> Vec<Kind> {
    board.pieces().filter(|(_, p)| p.side == side && p.kind != Kind::General).map(|(_, p)| p.kind).collect()
}

/// `pieces` có nằm gọn trong `limit` không, tính cả số lượng từng loại.
fn within(pieces: &[Kind], limit: &[Kind]) -> bool {
    let count = |list: &[Kind], k: Kind| list.iter().filter(|&&x| x == k).count();
    pieces.iter().all(|&k| count(pieces, k) <= count(limit, k))
}

// ---------------------------------------------------------------- Thế nào là bắt

/// Các quân mà nước `mv` vừa tạo ra mối bắt mới (ô của chúng sau khi đi). Mối bắt đã có sẵn từ trước
/// thì không tính. Quân đứng yên nhưng được mở đường, như đổi ngòi pháo, vẫn tính.
pub fn chased_by(before: &Board, mv: Move) -> Vec<Pos> {
    let Some(side) = before.get(mv.from).map(|p| p.side) else {
        return Vec::new();
    };
    let mut after = before.clone();
    after.apply(mv);
    // Đang bị chiếu thì chưa ăn quân ngay được, nhưng quân nào đã nhắm sẵn từ trước vẫn là mối bắt cũ.
    let old: Vec<(Pos, Pos)> = if before.in_check(side) {
        before
            .pieces()
            .filter(|(_, p)| p.side == side)
            .flat_map(|(from, _)| before.pseudo_moves(from).into_iter().map(move |to| (from, to)))
            .collect()
    } else {
        threats(before, side)
    };
    let still_there: HashSet<(Pos, Pos)> =
        old.into_iter().map(|(from, to)| (if from == mv.from { mv.to } else { from }, to)).collect();
    let mut out = Vec::new();
    for threat in threats(&after, side) {
        if !still_there.contains(&threat) && !out.contains(&threat.1) {
            out.push(threat.1);
        }
    }
    out
}

/// Mọi mối bắt (quân bắt, quân bị bắt) của một bên, nếu tới lượt bên đó đi.
fn threats(board: &Board, side: Side) -> Vec<(Pos, Pos)> {
    let mut out = Vec::new();
    for (from, piece) in board.pieces() {
        // Tướng và chốt được phép bắt mãi.
        if piece.side != side || matches!(piece.kind, Kind::General | Kind::Soldier) {
            continue;
        }
        for to in board.pseudo_moves(from) {
            if board.get(to).is_some() && board.is_safe(Move { from, to }) && is_chase(board, from, to) {
                out.push((from, to));
            }
        }
    }
    out
}

fn is_chase(board: &Board, from: Pos, to: Pos) -> bool {
    let (Some(attacker), Some(victim)) = (board.get(from), board.get(to)) else {
        return false;
    };
    match victim.kind {
        Kind::General => return false,
        Kind::Soldier if !victim.side.crossed_river(to) => return false,
        _ => {}
    }
    // Hai quân cùng loại ăn được nhau là đòi đổi. Quân kia không ăn lại được (mã bị cản chân) thì vẫn là bắt.
    if attacker.kind == victim.kind && board.legal_moves_from(to).contains(&from) {
        return false;
    }
    // Mã, pháo bắt xe thì có căn thật cũng là bắt.
    if victim.kind == Kind::Chariot && matches!(attacker.kind, Kind::Horse | Kind::Cannon) {
        return true;
    }
    is_pinned(board, to) || !has_real_protector(board, Move { from, to })
}

/// Quân có nước để đi, nhưng đi nước nào cũng lộ tướng.
fn is_pinned(board: &Board, at: Pos) -> bool {
    let moves = board.pseudo_moves(at);
    !moves.is_empty() && !moves.into_iter().any(|to| board.is_safe(Move { from: at, to }))
}

/// Căn thật: ăn xong thì đối phương ăn lại được đúng luật. Căn giả (quân giữ bị ghim...) thì không.
fn has_real_protector(board: &Board, capture: Move) -> bool {
    let mut after = board.clone();
    after.apply(capture);
    let to = capture.to;
    let Some(taker) = after.get(to) else { return false };
    after
        .pieces()
        .filter(|(_, p)| p.side != taker.side)
        .any(|(from, _)| after.pseudo_moves(from).contains(&to) && after.is_safe(Move { from, to }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Game, Status};

    fn board(fen: &str) -> Board {
        Board::from_fen(fen).unwrap().0
    }

    fn game(fen: &str) -> Game {
        let (b, t) = Board::from_fen(fen).unwrap();
        Game::from_position(b, t)
    }

    fn mv(uci: &str) -> Move {
        Move::from_uci(uci).unwrap()
    }

    fn play(g: &mut Game, moves: &str) {
        for m in moves.split(' ') {
            assert!(g.play(mv(m)), "{m} không đi được, trạng thái {:?}", g.status);
        }
    }

    /// Các quân mà một nước vừa bắt, ghi bằng tên ô.
    fn chased(fen: &str, uci: &str) -> String {
        let b = board(fen);
        assert!(b.legal_moves_from(mv(uci).from).contains(&mv(uci).to), "{uci} không hợp lệ trong {fen}");
        let names: Vec<String> =
            chased_by(&b, mv(uci)).iter().map(|(c, r)| format!("{}{}", (b'a' + *c as u8) as char, 9 - r)).collect();
        names.join(" ")
    }

    /// Đi lặp đoạn `cycle` tới khi có phán quyết. Trả về các nước có lời nhắc, số nước đã đi, phán quyết.
    fn ending(fen: &str, cycle: &str) -> (Vec<usize>, usize, String) {
        let mut g = game(fen);
        let mut notices = Vec::new();
        for m in cycle.split(' ').cycle().take(40) {
            if g.status != Status::Playing {
                break;
            }
            play(&mut g, m);
            if g.warning().is_some() {
                notices.push(g.history.len());
            }
        }
        let ruling = g.ruling().unwrap();
        // Thua vì luật lặp thì phải là ngay sau nước của bên thua.
        if let Ruling::Loses(side, _) = ruling {
            assert_eq!(side, g.turn.opponent());
            assert_eq!(g.status, Status::Won(g.turn));
        }
        (notices, g.history.len(), ruling.to_string())
    }

    fn verdict(fen: &str, cycle: &str) -> String {
        ending(fen, cycle).2
    }

    #[test]
    fn what_is_a_chase() {
        // Xe bắt pháo: không căn, có căn thật, căn giả vì xe giữ bị ghim.
        assert_eq!(chased("4k4/9/9/8R/c8/9/9/9/9/3K5 w", "i6i5"), "a5");
        assert_eq!(chased("r3k4/9/9/8R/c8/9/9/9/9/3K5 w", "i6i5"), "");
        assert_eq!(chased("9/Rr1k5/9/8R/1c7/9/9/9/9/4K4 w", "i6i5"), "b5");
        // Pháo, mã bắt xe thì có căn thật cũng là bắt.
        assert_eq!(chased("r3k4/9/9/4P3C/r3P4/9/9/9/9/3K5 w", "i6i5"), "a5");
        assert_eq!(chased("4k4/9/4r4/9/4r4/9/9/1N7/9/3K5 w", "b2d3"), "e5");
        // Cùng loại ăn lại được là đòi đổi; mã kia bị cản chân thì vẫn là bắt.
        assert_eq!(chased("4k4/9/9/8R/r8/9/9/9/9/3K5 w", "i6i5"), "");
        assert_eq!(chased("5k3/9/9/9/4n4/9/9/1N7/9/3K5 w", "b2d3"), "");
        assert_eq!(chased("5k3/9/9/9/4n4/4P4/9/1N7/9/3K5 w", "b2d3"), "e5");
        // Chốt chưa qua sông không tính, đã qua sông thì tính.
        assert_eq!(chased("4k4/9/8R/p8/9/9/9/9/9/3K5 w", "i7i6"), "");
        assert_eq!(chased("4k4/9/9/9/8R/p8/9/9/9/3K5 w", "i5i4"), "a4");
        // Tướng và chốt được phép bắt.
        assert_eq!(chased("4k4/9/9/9/2n6/P8/9/9/9/3K5 w", "a4a5"), "");
        assert_eq!(chased("5k3/9/9/9/9/9/9/3n5/9/3K5 w", "d0d1"), "");
        // Quân có căn thật nhưng bị ghim.
        assert_eq!(chased("4k4/8R/r3n4/9/9/9/9/9/9/3KR4 w", "i8i7"), "e7");
        assert_eq!(chased("4k4/8R/r3n4/9/9/9/9/9/9/3K5 w", "i8i7"), "");
        // Mối bắt có sẵn thì không tính lại, kể cả khi vừa chạy khỏi nước chiếu.
        assert_eq!(chased("4k4/9/9/9/c7R/9/9/9/9/3K5 w", "d0d1"), "");
        assert_eq!(chased("5k3/9/3r5/9/c7R/9/9/9/9/3K5 w", "d0e0"), "");
        // Đổi ngòi cho pháo đứng yên.
        assert_eq!(chased("4k4/9/9/4N4/n7C/9/9/9/9/3K5 w", "e6c5"), "a5");
    }

    #[test]
    fn repetition_verdicts() {
        let cycle = "i6i5 a5a6 i5i6 a6a5";
        assert_eq!(verdict("r3k4/9/9/8R/c8/9/9/9/9/3K5 w", cycle), "thế cờ lặp lại 5 lần");
        assert_eq!(verdict("9/Rr1k5/9/8R/1c7/9/9/9/9/4K4 w", "i6i5 b5b6 i5i6 b6b5"), "Đỏ bắt mãi");
        assert_eq!(verdict("r3k4/9/9/4P3C/r3P4/9/9/9/9/3K5 w", cycle), "Đỏ bắt mãi");
        assert_eq!(
            verdict("4k4/9/9/c8/n7R/9/9/9/9/3K5 w", "i5i6 e9e8 i6i5 e8e9"),
            "đuổi bắt nhiều quân, lặp lại 5 lần"
        );
        assert_eq!(verdict("3k5/9/9/9/9/C8/8r/9/9/4K4 b", "i3i4 a4a3 i4i3 a3a4"), "Đen bắt mãi");
        // 7 lần liên tục là thua (nước 13), nhắc sau khi đối phương đáp lại lần 6 (nước 12).
        let end = |n, r: &str| (vec![12], n, r.to_string());
        assert_eq!(ending("4k4/9/9/8R/c8/9/9/9/9/3K5 w", cycle), end(13, "Đỏ bắt mãi"));
        assert_eq!(ending("3k5/8R/9/9/9/9/9/9/9/4K4 w", "i8i9 d9d8 i9i8 d8d9"), end(13, "Đỏ chiếu mãi"));
        // Đòi đổi mãi, không ai phạm lỗi: nhắc ở lần 4, hoà ở lần 5.
        assert_eq!(ending("4k4/9/9/8R/r8/9/9/9/9/3K5 w", cycle), end(16, "thế cờ lặp lại 5 lần"));
    }

    /// Xét thẳng trên từng loại nước: c = chiếu, a/b = bắt quân a/b, . = nước được phép.
    #[test]
    fn mixed_offenses() {
        fn check(red: &str, black: &str) -> String {
            let victims = |k| match k {
                'a' => vec![(4, 4)],
                'b' => vec![(5, 4)],
                _ => vec![],
            };
            let kinds: Vec<(Side, char, Vec<Pos>)> = red
                .chars()
                .zip(black.chars())
                .flat_map(|(r, b)| [(Side::Red, r, victims(r)), (Side::Black, b, victims(b))])
                .collect();
            let steps: Vec<Step> = kinds
                .iter()
                .map(|(side, k, chased)| {
                    let at = if *side == Side::Red { (8, 8) } else { (1, 1) };
                    Step { side: *side, mv: Move { from: at, to: at }, check: *k == 'c', chased }
                })
                .collect();
            judge(&steps).to_string()
        }
        assert_eq!(check("caca", "...."), "một chiếu một bắt, lặp lại 5 lần");
        assert_eq!(check("c.c.", "...."), "thế cờ lặp lại 5 lần");
        assert_eq!(check("aaaa", "a.a."), "Đỏ bắt mãi");
        assert_eq!(check("aaaa", "bbbb"), "hai bên cùng bắt mãi");
        assert_eq!(check("cccc", "cccc"), "hai bên cùng chiếu mãi");
        assert_eq!(check("cccc", "aaaa"), "Đỏ chiếu mãi");
        assert_eq!(check("aaaa", "cccc"), "Đen chiếu mãi");
    }

    #[test]
    fn chasing_must_repeat_a_position() {
        // Đuổi 7 lần liên tục nhưng mỗi lần một thế cờ mới: không cấm. Quay lại thế cũ mới thua.
        let mut g = game("4k4/9/8R/9/9/9/9/9/9/c2K5 w");
        play(&mut g, "i7i0 a0a1 i0i1 a1a2 i1i2 a2a3 i2i3 a3a4 i3i4 a4a5 i4i5 a5a6 i5i6");
        assert_eq!(g.status, Status::Playing);
        play(&mut g, "a6a5 i6i5");
        assert_eq!(g.ruling(), Some(Ruling::Loses(Side::Red, Violation::PerpetualChase)));
        assert!(!g.play(mv("a5a6")), "ván đã kết thúc");
        // Đọc lại ván cũ thì đi tiếp qua chỗ bị xử; lùi lại thì vẫn thấy phán quyết ở đúng chỗ đó.
        assert!(g.replay(mv("a5a6")));
        assert!(g.undo());
        assert_eq!(g.status, Status::Won(Side::Black));
        assert!(g.undo());
        assert_eq!(g.status, Status::Playing);

        // Đổi nước sau khi được nhắc thì đếm lại từ đầu.
        let mut g = game("4k4/9/9/8R/c8/9/9/9/9/3K5 w");
        for _ in 0..3 {
            play(&mut g, "i6i5 a5a6 i5i6 a6a5");
        }
        play(&mut g, "d0d1 e9e8 i6i5 a5a6 i5i6 a6a5");
        assert_eq!(g.status, Status::Playing);
    }

    #[test]
    fn real_game_black_chases_a_stuck_pawn() {
        let mut g = game("6P2/4P4/3k5/9/9/9/9/8B/4K2C1/6B1c w");
        play(&mut g, "g9h9");
        for _ in 0..3 {
            play(&mut g, "i0h0 h9i9 h0i0 i9h9");
        }
        assert!(g.warning().unwrap().starts_with("Đen đã bắt mãi 6"));
        play(&mut g, "i0h0");
        assert_eq!(g.ruling(), Some(Ruling::Loses(Side::Black, Violation::PerpetualChase)));
    }

    #[test]
    fn repeats_are_counted_over_the_whole_game() {
        // Về thế ban đầu sau 4, 12, 16, 22 nước: không cách đều, xen giữa là những nước khác.
        let mut g = Game::default();
        play(&mut g, "a0a1 a9a8 a1a0 a8a9 h0g2 h9g7 i0i1 i9i8 i1i0 i8i9 g2h0 g7h9 b0c2 b9c7 c2b0 c7b9");
        assert_eq!(g.warning().unwrap(), "Thế cờ lặp lần 4. Lặp lần nữa thì hoà: thế cờ lặp lại 5 lần");
        play(&mut g, "a0a2 a9a7 a2a1 a7a8 a1a0 a8a9");
        assert_eq!((g.status, g.ruling()), (Status::Draw, Some(Ruling::Draw(DrawReason::Repetition))));
        assert_eq!(g.drawn_repeats(), [0, 4, 12, 16, 22]);
        // Trong nhật ký: đánh dấu cả thế xuất phát, và lùi lại xem vẫn còn.
        let (tree, last) = crate::tree::MoveTree::from_game(&g);
        let path = tree.path(last);
        let marked = vec![None, Some(path[3]), Some(path[11]), Some(path[15]), Some(path[21])];
        assert_eq!(tree.drawn_repeats(last), marked);
        assert_eq!(tree.drawn_repeats(Some(path[2])), marked);
    }

    #[test]
    fn eighty_moves_without_capture() {
        // Xe Đỏ và xe Đen đi vòng quanh hai vùng khác nhau, không ăn quân, không lặp đủ 5 lần.
        let mut g = game("r3k4/9/9/9/9/9/9/9/9/5K2R w");
        let mut seed = 1u32;
        while g.status == Status::Playing {
            let mut quiet = g.all_legal_moves();
            quiet.retain(|&m| {
                let mut after = g.board.clone();
                after.apply(m).is_none() && !after.in_check(g.turn.opponent())
            });
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            assert!(g.play(quiet[(seed >> 16) as usize % quiet.len()]));
        }
        assert_eq!(g.ruling(), Some(Ruling::Draw(DrawReason::NoCapture)));
        assert_eq!(g.history.len(), 81);
        // Ván cũ dài hơn 80 nước vẫn mở được.
        let from = g.board.find_general(g.turn).unwrap();
        let to = g.board.legal_moves_from(from)[0];
        assert!(g.replay(Move { from, to }));
        assert_eq!(Game::from_save_text(&g.to_save_text()).unwrap().history.len(), 82);
    }

    #[test]
    fn draws_by_material() {
        use DrawReason::*;
        let draw = |fen: &str| material_draw(&board(fen));
        assert_eq!(draw("2bakab2/4a4/9/9/9/9/9/4B4/4A4/2BAK4"), Some(NoAttackers));
        // Pháo và 2 tượng gặp 2 tượng, pháo gặp sĩ, pháo gặp pháo.
        assert_eq!(draw("2b1k1b2/9/9/9/9/9/9/9/8C/2B2KB2"), Some(NotEnough));
        assert_eq!(draw("2b2kb2/8c/9/9/9/9/9/9/9/2B1K1B2"), Some(NotEnough));
        assert_eq!(draw("3ak4/9/9/9/9/9/9/9/8C/5K3"), Some(NotEnough));
        assert_eq!(draw("3k5/8c/9/9/9/9/9/9/9/4KA3"), Some(NotEnough));
        assert_eq!(draw("4k4/8c/9/9/9/9/9/9/8C/5K3"), Some(NotEnough));
        assert_eq!(draw("3ak4/9/9/9/9/9/9/9/8C/2B2K3"), None);
        assert_eq!(draw("2b1k4/8c/9/9/9/9/9/9/8C/2B2K3"), None);
        assert_eq!(draw("3aka3/9/9/9/9/9/9/9/8C/5K3"), None);
        assert_eq!(draw("2bak4/9/9/9/9/9/9/9/8C/5K3"), None);
        assert_eq!(draw("4k4/9/9/9/8P/9/9/9/9/5K3"), None);
        assert_eq!(draw("4k4/9/9/9/8N/9/9/9/9/5K3"), None);
        // Chốt lụt.
        assert_eq!(draw("P3k1P2/9/9/9/9/9/9/9/9/p1ppK3p"), Some(StuckPawns));
        assert_eq!(draw("PP2k4/9/9/9/9/9/9/9/9/5K3"), Some(StuckPawns));
        assert_eq!(draw("PP1PkP1P1/9/b3b4/9/9/9/9/4B3B/9/pp1p1K1pp"), Some(StuckPawns));
        assert_eq!(draw("1Pbak4/9/4b4/9/9/9/9/4B4/9/1p1AK1B2"), Some(StuckPawns));
        assert_eq!(draw("P3k4/7P1/9/9/9/9/9/9/9/p3K4"), None);
        assert_eq!(draw("P3k4/9/9/9/9/9/P8/9/9/p3K4"), None);
        assert_eq!(draw("PP2k4/4a4/9/9/9/9/9/9/9/p3K4"), None);
        assert_eq!(draw("1Pbak4/4a4/4b4/9/9/9/9/4B4/4A4/1p1AK1B2"), None);
    }

    #[test]
    fn material_draw_ends_the_game_but_mate_comes_first() {
        let mut g = game("P3k4/7P1/9/9/9/9/9/9/9/p4K3 w");
        play(&mut g, "h8h9");
        assert_eq!((g.status, g.ruling()), (Status::Draw, Some(Ruling::Draw(DrawReason::StuckPawns))));
        assert_eq!(game("4k4/9/9/9/9/9/9/9/9/5K3 w").ruling(), Some(Ruling::Draw(DrawReason::NoAttackers)));
        // Pháo tượng thắng sĩ; một chốt lụt làm 2 sĩ hết nước đi.
        for (fen, m) in [("9/9/4ka3/9/9/9/9/3KB4/9/6C2 w", "g0e0"), ("3ak2P1/4a4/9/9/9/9/9/9/9/4K4 w", "h9g9")] {
            let mut g = game(fen);
            assert_eq!(g.status, Status::Playing);
            play(&mut g, m);
            assert_eq!((g.status, g.ruling()), (Status::Won(Side::Red), None));
        }
    }
}
