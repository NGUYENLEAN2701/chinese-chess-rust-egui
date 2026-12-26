//! Dựng lại ván cờ từ các gói tin mà máy chủ Ziga gửi cho trang web.
//!
//! Mỗi gói: độ dài (i16), loại (i8), số thứ tự (i32), rồi nội dung; số viết theo big-endian,
//! chuỗi là độ dài i16 + UTF-8. Toạ độ nước đi luôn nhìn từ bên Đỏ: cột 0-8 từ trái, hàng 0-9
//! từ dưới lên (đúng như UCI).

use crate::game::{Board, Game, Kind, Move, Piece, ROWS, Side, Status, in_bounds};
use crate::record::{GameInfo, Outcome};
use std::collections::HashMap;

/// Loại gói được dùng. Các loại khác (đăng nhập, tiền, chat...) không bao giờ được đọc nội dung.
mod kind {
    pub const START: i8 = 26;
    pub const TABLE_INFO: i8 = 27;
    pub const MOVE: i8 = 28;
    pub const EVENT: i8 = 29;
    /// Lật quân: chỉ có trong cờ úp.
    pub const FLIP: i8 = 30;
    pub const FINISH: i8 = 36;
    pub const LEAVE: i8 = 39;
    pub const SYNC: i8 = 51;
    pub const JOIN: i8 = -58;
    pub const PREPARE: i8 = -67;
}

/// Các loại gói trong bàn có đánh số thứ tự (gửi lại sau khi rớt mạng thì trùng số).
const NUMBERED: [i8; 31] = [
    26, 28, 29, 30, 31, 33, 35, 36, 38, 39, 40, 41, 44, 48, 50, 78, 81, 82, 85, 119, 120, 122, -2, -3, -11, -33, -39,
    -58, -66, -99, -108,
];

pub enum Event {
    Started,
    Moved,
    /// Ván kết thúc (hoặc bị ngắt), sẵn sàng để lưu.
    Finished(Finished),
    /// Không ghi ván này, kèm lý do.
    Ignored(&'static str),
}

pub struct Finished {
    pub game: Game,
    pub info: GameInfo,
    /// Bên người dùng cầm, biết được khi họ tự đi (`None`: chỉ xem người khác).
    pub my_side: Option<Side>,
}

struct Live {
    game: Game,
    red: String,
    black: String,
    my_side: Option<Side>,
    notes: Vec<String>,
    reason: Option<i8>,
}

#[derive(Default)]
pub struct Recorder {
    players: HashMap<i8, String>,
    last_index: i32,
    /// Vị trí (trên bàn Ziga) của bên Đỏ và bên Đen.
    sides: (i8, i8),
    live: Option<Live>,
    /// Nước vừa gửi lên mà máy chủ chưa báo lại.
    pending: Option<[i8; 4]>,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn i8(&mut self) -> Option<i8> {
        Some(self.take(1)?[0] as i8)
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }
    fn string(&mut self) -> Option<String> {
        let n = u16::from_be_bytes(self.take(2)?.try_into().ok()?);
        Some(String::from_utf8_lossy(self.take(n as usize)?).into_owned())
    }
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn to_move(m: [i8; 4]) -> Option<Move> {
    let at = |c: i8, r: i8| {
        let pos = (c as i32, ROWS - 1 - r as i32);
        in_bounds(pos).then_some(pos)
    };
    Some(Move { from: at(m[0], m[1])?, to: at(m[2], m[3])? })
}

impl Live {
    fn play(&mut self, mv: Move) -> bool {
        // Ziga xử lặp thế khác app cờ tướng: cứ ghi tiếp, lúc lưu mới cắt (xem `cut_after_ruling`).
        if self.game.ruling().is_some() {
            self.game.status = Status::Playing;
        }
        self.game.play(mv)
    }
}

impl Recorder {
    pub fn game(&self) -> Option<&Game> {
        self.live.as_ref().map(|l| &l.game)
    }

    pub fn names(&self) -> Option<(&str, &str)> {
        self.live.as_ref().map(|l| (l.red.as_str(), l.black.as_str()))
    }

    /// Bên người dùng cầm trong ván đang ghi.
    pub fn my_side(&self) -> Option<Side> {
        self.live.as_ref()?.my_side
    }

    /// Gói trang web gửi đi. Chỉ quan tâm nước đi; gói khác (có cả gói đăng nhập) bỏ ngay.
    pub fn sent(&mut self, packet: &[u8]) {
        if packet.len() == 11 && packet[2] as i8 == kind::MOVE {
            self.pending = Some(std::array::from_fn(|i| packet[7 + i] as i8));
            if let Some(l) = &mut self.live {
                l.my_side.get_or_insert(l.game.turn);
            }
        }
    }

    /// Gói nhận về.
    pub fn received(&mut self, packet: &[u8]) -> Vec<Event> {
        let mut out = Vec::new();
        if packet.len() >= 7 {
            let ty = packet[2] as i8;
            let index = i32::from_be_bytes([packet[3], packet[4], packet[5], packet[6]]);
            // Gói cụt thì bỏ qua.
            let _ = self.handle(ty, index, Reader(&packet[7..]), &mut out);
        }
        out
    }

    fn handle(&mut self, ty: i8, index: i32, mut r: Reader, out: &mut Vec<Event>) -> Option<()> {
        if NUMBERED.contains(&ty) {
            if index <= self.last_index {
                return None;
            }
            // Nước đi chỉ tính là đã nhận khi đi được (xem dưới), để gói gửi lại còn dùng được.
            if ty != kind::MOVE {
                self.last_index = index;
            }
        }
        match ty {
            kind::TABLE_INFO => {
                self.interrupt("Rời bàn khi ván chưa xong.", out);
                self.last_index = 0;
                self.players.clear();
                r.i32()?;
                self.read_players(&mut r);
            }
            kind::PREPARE => self.last_index = 0,
            kind::JOIN => self.read_players(&mut r),
            kind::LEAVE => {
                self.players.remove(&r.i8()?);
            }
            kind::START => {
                let (first, last) = (r.i8()?, r.i8()?);
                self.interrupt("Ván chưa xong thì ván mới bắt đầu.", out);
                self.begin(Game::default(), first, last);
                out.push(Event::Started);
            }
            kind::MOVE => {
                let raw = [r.i8()?, r.i8()?, r.i8()?, r.i8()?];
                if self.apply(to_move(raw)?) {
                    self.last_index = index;
                    self.pending = None;
                    out.push(Event::Moved);
                }
            }
            kind::FLIP if self.live.take().is_some() => out.push(Event::Ignored("Đây là cờ úp, app chỉ ghi cờ tướng.")),
            kind::EVENT => {
                let reason = r.i8()?;
                // 2 = chiếu tướng, 3 = chiếu hết: không cần ghi chú.
                if !(2..=3).contains(&reason)
                    && let Some(l) = &mut self.live
                {
                    l.reason = Some(reason);
                }
            }
            kind::FINISH => {
                let winner = r.i8()?;
                self.flush_pending();
                self.finish(winner, out);
            }
            kind::SYNC => self.sync(&mut r, out)?,
            _ => {}
        }
        Some(())
    }

    fn read_players(&mut self, r: &mut Reader) {
        while !r.is_empty() {
            let one = (|| {
                let name = r.string()?;
                let position = r.i8()?;
                r.take(1 + 4)?; // trạng thái, tiền
                r.string()?; // ảnh đại diện
                r.take(4 + 3)?; // cấp, và ba cờ đúng/sai
                Some((position, name))
            })();
            let Some((position, name)) = one else { return };
            self.players.insert(position, name);
        }
    }

    fn begin(&mut self, game: Game, first: i8, last: i8) {
        let name = |p| self.players.get(&p).cloned().unwrap_or_default();
        self.live = Some(Live {
            game,
            red: name(first),
            black: name(last),
            my_side: None,
            notes: Vec::new(),
            reason: None,
        });
        self.sides = (first, last);
        self.pending = None;
    }

    fn apply(&mut self, mv: Move) -> bool {
        if self.live.as_mut().is_some_and(|l| l.play(mv)) {
            return true;
        }
        // Phòng khi máy chủ không báo lại nước của chính mình: đi nước đang chờ rồi thử lại.
        self.flush_pending() && self.live.as_mut().is_some_and(|l| l.play(mv))
    }

    fn flush_pending(&mut self) -> bool {
        let (Some(p), Some(l)) = (self.pending.take(), &mut self.live) else { return false };
        let turned = [8 - p[0], 9 - p[1], 8 - p[2], 9 - p[3]];
        [p, turned].into_iter().filter_map(to_move).any(|m| l.play(m))
    }

    /// Bàn cờ gửi lại sau khi rớt mạng, hoặc khi vào xem giữa ván.
    fn sync(&mut self, r: &mut Reader, out: &mut Vec<Event>) -> Option<()> {
        let playing = r.i8()? == 2;
        r.take(8)?; // thời gian mỗi ván, mỗi nước
        if !playing || r.is_empty() {
            return Some(());
        }
        let (first, last) = (r.i8()?, r.i8()?);
        r.take(12)?; // đồng hồ
        let turn = if r.i8()? == 0 { Side::Red } else { Side::Black };
        if r.0.len() != 32 * 3 {
            // Cờ úp gửi 6 byte mỗi quân.
            if self.live.take().is_some() {
                out.push(Event::Ignored("Đây là cờ úp, app chỉ ghi cờ tướng."));
            }
            return Some(());
        }
        use Kind::*;
        const KINDS: [Kind; 16] = [
            General, Advisor, Advisor, Elephant, Elephant, Chariot, Chariot, Horse, Horse, Cannon, Cannon, Soldier,
            Soldier, Soldier, Soldier, Soldier,
        ];
        let mut board = Board::empty();
        for i in 0..32 {
            let (c, row, dead) = (r.i8()?, r.i8()?, r.i8()?);
            let pos = (c as i32, ROWS - 1 - row as i32);
            if dead != 1 && in_bounds(pos) {
                let side = if i < 16 { Side::Red } else { Side::Black };
                board.set(pos, Some(Piece { side, kind: KINDS[i % 16] }));
            }
        }
        board.validate(turn).ok()?;
        if let Some(l) = &mut self.live {
            if let Some(missed) = path_to(&l.game, &board, turn) {
                let moved = !missed.is_empty();
                for mv in missed {
                    l.play(mv);
                }
                if moved {
                    out.push(Event::Moved);
                }
                return Some(());
            }
            self.interrupt("Mất kết nối, thiếu một số nước sau đó.", out);
        }
        let from_start = board == Board::initial() && turn == Side::Red;
        self.begin(Game::from_position(board, turn), first, last);
        if !from_start && let Some(l) = &mut self.live {
            l.notes.push("Ghi từ giữa ván.".into());
        }
        out.push(Event::Started);
        Some(())
    }

    /// Đóng ván đang ghi mà không có kết quả.
    pub fn interrupt(&mut self, why: &str, out: &mut Vec<Event>) {
        let Some(mut l) = self.live.take() else { return };
        if !l.game.history.is_empty() {
            l.notes.push(why.into());
            out.push(Event::Finished(l.done(Outcome::Unknown)));
        }
    }

    fn finish(&mut self, winner: i8, out: &mut Vec<Event>) {
        let Some(l) = self.live.take() else { return };
        if l.game.history.is_empty() {
            return out.push(Event::Ignored("Ván kết thúc khi chưa đi nước nào."));
        }
        let result = if winner < 0 {
            Outcome::Draw
        } else if winner == self.sides.0 {
            Outcome::RedWins
        } else if winner == self.sides.1 {
            Outcome::BlackWins
        } else {
            Outcome::Unknown
        };
        out.push(Event::Finished(l.done(result)));
    }
}

impl Live {
    fn done(mut self, result: Outcome) -> Finished {
        let reason = match self.reason {
            Some(0) => "Lộ mặt tướng.",
            Some(4) => "Lặp nước 3 lần.",
            Some(5) => "Hết giờ.",
            Some(6) => "Đầu hàng.",
            Some(7) => "Chiếu liên tục 10 lần.",
            Some(8) => "Đuổi mãi một quân.",
            _ => "",
        };
        if !reason.is_empty() {
            self.notes.push(reason.into());
        }
        let info = GameInfo {
            red: self.red,
            black: self.black,
            result,
            site: "zigavn.com".into(),
            notes: self.notes.join("\n"),
            ..Default::default()
        };
        Finished { game: self.game, info, my_side: self.my_side }
    }
}

/// Tìm tối đa 2 nước nối từ thế hiện tại tới `target` (bù cho lúc rớt mạng ngắn).
fn path_to(game: &Game, target: &Board, turn: Side) -> Option<Vec<Move>> {
    let moves = |b: &Board, side: Side| -> Vec<Move> {
        b.pieces()
            .filter(|(_, p)| p.side == side)
            .flat_map(|(from, _)| b.legal_moves_from(from).into_iter().map(move |to| Move { from, to }))
            .collect()
    };
    if game.board == *target && game.turn == turn {
        return Some(Vec::new());
    }
    for m1 in moves(&game.board, game.turn) {
        let mut b1 = game.board.clone();
        b1.apply(m1);
        if game.turn != turn {
            if b1 == *target {
                return Some(vec![m1]);
            }
            continue;
        }
        for m2 in moves(&b1, game.turn.opponent()) {
            let mut b2 = b1.clone();
            b2.apply(m2);
            if b2 == *target {
                return Some(vec![m1, m2]);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(ty: i8, index: i32, body: &[u8]) -> Vec<u8> {
        let mut p = ((body.len() + 5) as i16).to_be_bytes().to_vec();
        p.push(ty as u8);
        p.extend(index.to_be_bytes());
        p.extend(body);
        p
    }

    fn player(name: &str, pos: u8) -> Vec<u8> {
        let mut b = (name.len() as u16).to_be_bytes().to_vec();
        b.extend(name.as_bytes());
        b.extend([pos, 1, 0, 0, 0, 100, 0, 2, b'a', b'v', 0, 0, 0, 5, 0, 0, 0]);
        b
    }

    fn table(names: &[(&str, u8)]) -> Vec<u8> {
        let mut b = vec![0, 0, 0, 1];
        names.iter().for_each(|(n, p)| b.extend(player(n, *p)));
        packet(27, 0, &b)
    }

    fn mv(index: i32, uci: &str) -> Vec<u8> {
        let b = uci.as_bytes();
        packet(28, index, &[b[0] - b'a', b[1] - b'0', b[2] - b'a', b[3] - b'0', 0, 0, 0, 60])
    }

    fn feed(r: &mut Recorder, ps: &[Vec<u8>]) -> Vec<Event> {
        ps.iter().flat_map(|p| r.received(p)).collect()
    }

    fn done(ev: Vec<Event>) -> Finished {
        ev.into_iter().find_map(|e| if let Event::Finished(f) = e { Some(f) } else { None }).expect("chưa kết thúc")
    }

    fn sync(g: &Game) -> Vec<u8> {
        let mut b = vec![2, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0];
        b.extend([0; 12]);
        b.push(u8::from(g.turn == Side::Black));
        for side in [Side::Red, Side::Black] {
            for (kind, n) in [
                (Kind::General, 1), (Kind::Advisor, 2), (Kind::Elephant, 2), (Kind::Chariot, 2), (Kind::Horse, 2),
                (Kind::Cannon, 2), (Kind::Soldier, 5),
            ] {
                let mut at: Vec<_> = g.board.pieces().filter(|(_, p)| p.side == side && p.kind == kind).collect();
                for _ in 0..n {
                    match at.pop() {
                        Some(((c, r), _)) => b.extend([c as u8, (9 - r) as u8, 0]),
                        None => b.extend([0, 0, 1]),
                    }
                }
            }
        }
        packet(51, 0, &b)
    }

    #[test]
    fn full_game_with_duplicates() {
        let mut r = Recorder::default();
        // Ngồi ghế 1 mà đi trước: vẫn là Đỏ.
        feed(&mut r, &[table(&[("Bình", 0)]), packet(-58, 1, &player("An", 1)), packet(26, 2, &[1, 0])]);
        assert_eq!(r.names(), Some(("An", "Bình")));
        r.sent(&mv(0, "h2e2")[..11]);
        let ev = feed(&mut r, &[mv(3, "h2e2"), mv(4, "h9g7"), mv(4, "h9g7"), mv(3, "h2e2"), mv(5, "h0g2")]);
        assert_eq!(ev.len(), 3);
        let f = done(feed(&mut r, &[packet(29, 6, &[6, 0]), packet(36, 7, &[1])]));
        assert_eq!(f.game.uci_moves(), ["h2e2", "h9g7", "h0g2"]);
        assert_eq!(f.my_side, Some(Side::Red));
        assert_eq!((f.info.result, f.info.notes.as_str()), (Outcome::RedWins, "Đầu hàng."));
        // Ván sau cùng bàn: số thứ tự đếm lại từ đầu, chỉ xem, hoà.
        let f = done(feed(
            &mut r,
            &[packet(-67, 0, &[]), packet(26, 1, &[0, 1]), mv(2, "b2e2"), mv(3, "b9c7"), packet(36, 4, &[0xff])],
        ));
        assert_eq!((f.info.red.as_str(), f.info.result, f.my_side), ("Bình", Outcome::Draw, None));
    }

    #[test]
    fn own_moves_not_echoed() {
        for sent in ["h2e2", "b7e7"] {
            let mut r = Recorder::default();
            feed(&mut r, &[table(&[]), packet(26, 1, &[0, 1])]);
            r.sent(&mv(0, sent)[..11]);
            feed(&mut r, &[mv(2, "h9g7")]);
            r.sent(&mv(0, "h0g2")[..11]);
            let f = done(feed(&mut r, &[packet(36, 3, &[0])]));
            assert_eq!(f.game.uci_moves(), ["h2e2", "h9g7", "h0g2"]);
        }
    }

    #[test]
    fn missed_then_resent_and_sync() {
        let mut r = Recorder::default();
        // Gói 2 bị mất: gói 3 không đi được, sau đó máy chủ gửi lại cả hai.
        feed(&mut r, &[table(&[]), packet(26, 1, &[0, 1]), mv(3, "h9g7"), mv(2, "h2e2"), mv(3, "h9g7")]);
        assert_eq!(r.game().unwrap().history.len(), 2);
        // Đồng bộ khi thiếu 2 nước, rồi khi thế cờ hoàn toàn khác.
        let mut g = Game::default();
        for m in ["h2e2", "h9g7", "h0g2", "i9h9"] {
            g.play(Move::from_uci(m).unwrap());
        }
        feed(&mut r, &[sync(&g)]);
        assert_eq!(r.game().unwrap().uci_moves(), g.uci_moves());
        for m in ["i0h0", "b9c7", "h0h6"] {
            g.play(Move::from_uci(m).unwrap());
        }
        let f = done(feed(&mut r, &[sync(&g)]));
        assert_eq!(f.game.history.len(), 4);
        assert_eq!(r.game().unwrap().start_fen().split(' ').nth(1), Some("b"));
    }

    #[test]
    fn dark_chess_and_garbage() {
        let mut r = Recorder::default();
        let ev = feed(&mut r, &[table(&[]), packet(26, 1, &[0, 1]), mv(2, "h2e2"), packet(30, 3, &[1, 2])]);
        assert!(matches!(ev.last(), Some(Event::Ignored(_))));
        assert!(feed(&mut r, &[vec![], vec![1; 6], packet(28, 9, &[1]), packet(51, 0, &[2]), packet(36, 9, &[0])]).is_empty());
    }
}
