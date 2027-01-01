//! Giao diện egui: vẽ bàn cờ, xử lý click, bảng điều khiển và nhật ký nước đi.

use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use crate::analysis::{self, Analysis};
use crate::cloudbook::{self, BookResult, CloudBook, Entry};
use crate::engine::{self, Engine, Event, Info, Limit, Options, Score};
use crate::kypho::{KNodeId, Kypho, KYPHO_EXT};
use crate::record::{GameInfo, Outcome};
use crate::review::{self, Mark, Review};
use crate::sound::{Sfx, Sounds, Volume};
use crate::survey::{self, Phase, Survey};
use crate::tree::{Folded, MoveTree, NodeId, Token};
use crate::ziga::{self, Ziga};

/// Khoá lưu cấu hình engine trong bộ nhớ của eframe.
const OPTIONS_KEY: &str = "engine_options";
const SOUND_KEY: &str = "sound";
const BOOK_KEY: &str = "book_follow";
const HIDE_EVAL_KEY: &str = "hide_engine_eval";
const LEVEL_KEY: &str = "level";
const HINTS_KEY: &str = "engine_hints";
const TOOL_KEY: &str = "log_tool";
const ZIGA_DIR_KEY: &str = "ziga_dir";
const ZIGA_WATCHED_KEY: &str = "ziga_save_watched";
/// Đánh dấu đã nới cửa sổ cho bố cục có khung nhật ký riêng.
const LAYOUT_KEY: &str = "layout_log_panel";
/// Kích thước cửa sổ hợp với bố cục bàn cờ + khung nhật ký + khung chức năng.
const WIDE_SIZE: Vec2 = Vec2::new(1300.0, 800.0);
use crate::game::{Board, Game, Kind, Move, Piece, Pos, Side, Status, COLS, ROWS, SAVE_EXT};

const BOARD_BG: Color32 = Color32::from_rgb(222, 184, 135);
const LINE: Color32 = Color32::from_rgb(90, 55, 25);
const PIECE_FACE: Color32 = Color32::from_rgb(250, 236, 200);
const RED: Color32 = Color32::from_rgb(190, 30, 30);
const BLACK: Color32 = Color32::from_rgb(30, 30, 30);
const HINT: Color32 = Color32::from_rgb(40, 150, 60);
const LAST_MOVE: Color32 = Color32::from_rgb(40, 110, 220);
const HINT_ARROW: Color32 = Color32::from_rgba_premultiplied(200, 120, 0, 200);
/// Màu của từng phương án gợi ý, dùng chung cho mũi tên và vạch đầu dòng.
const LINE_COLORS: [Color32; analysis::MAX_LINES as usize] =
    [Color32::from_rgb(46, 125, 240), Color32::from_rgb(47, 163, 107), Color32::from_rgb(217, 138, 31)];
const BOOK_ARROW: Color32 = Color32::from_rgb(154, 69, 214);
const BOOK_TEXT: Color32 = Color32::from_rgb(178, 112, 230);
/// Chữ bên Đỏ ở những chỗ chữ nhỏ trên nền tối.
const RED_TEXT: Color32 = Color32::from_rgb(235, 90, 80);
const RED_ARROW: Color32 = Color32::from_rgb(210, 31, 18);
const BLACK_ARROW: Color32 = Color32::from_rgb(16, 22, 20);

/// Phần đang mở ở nửa dưới khung nhật ký.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Survey,
    Kypho,
    Book,
}

impl Tool {
    const ALL: [(Tool, &'static str); 3] =
        [(Tool::Survey, "Duyệt nước đi"), (Tool::Kypho, "Kỳ phổ"), (Tool::Book, "Thư viện")];

    fn config(self) -> &'static str {
        match self {
            Tool::Survey => "survey",
            Tool::Kypho => "kypho",
            Tool::Book => "book",
        }
    }
}

/// Độ mạnh của máy khi đi cờ: giới hạn theo độ sâu, theo thời gian, hoặc cả hai
/// (khi đó engine dừng ở giới hạn nào đến trước).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Level {
    use_depth: bool,
    depth: u32,
    use_time: bool,
    /// Giây mỗi nước.
    seconds: f32,
}

impl Default for Level {
    fn default() -> Self {
        Level { use_depth: true, depth: 5, use_time: false, seconds: 3.0 }
    }
}

impl Level {
    /// Các mức đặt sẵn: (tên, cấu hình).
    const PRESETS: [(&'static str, Level); 4] = [
        ("Dễ: độ sâu 1", Level { use_depth: true, depth: 1, use_time: false, seconds: 1.0 }),
        ("Vừa: độ sâu 5", Level { use_depth: true, depth: 5, use_time: false, seconds: 3.0 }),
        ("Khó: 1 giây/nước", Level { use_depth: false, depth: 20, use_time: true, seconds: 1.0 }),
        ("Đại kiện tướng: 3 giây/nước", Level { use_depth: false, depth: 30, use_time: true, seconds: 3.0 }),
    ];

    fn millis(self) -> u32 {
        (self.seconds * 1000.0).round().max(1.0) as u32
    }

    fn limit(self) -> Limit {
        match (self.use_depth, self.use_time) {
            (true, true) => Limit::DepthTime(self.depth, self.millis()),
            (false, true) => Limit::MoveTime(self.millis()),
            // Không tick ô nào (không nên xảy ra): dùng độ sâu.
            _ => Limit::Depth(self.depth),
        }
    }

    fn to_config(self) -> String {
        format!(
            "use_depth={} depth={} use_time={} seconds={}",
            u8::from(self.use_depth),
            self.depth,
            u8::from(self.use_time),
            self.seconds
        )
    }

    fn from_config(s: &str) -> Level {
        let mut l = Level::default();
        for part in s.split_whitespace() {
            match part.split_once('=') {
                Some(("use_depth", v)) => l.use_depth = v == "1",
                Some(("depth", v)) => l.depth = v.parse().unwrap_or(l.depth),
                Some(("use_time", v)) => l.use_time = v == "1",
                Some(("seconds", v)) => l.seconds = v.parse().unwrap_or(l.seconds),
                _ => {}
            }
        }
        l.depth = l.depth.clamp(1, 99);
        l.seconds = if l.seconds.is_finite() { l.seconds.clamp(0.1, 600.0) } else { 3.0 };
        if !l.use_depth && !l.use_time {
            l.use_depth = true;
        }
        l
    }

    /// Mô tả ngắn, ví dụ "độ sâu 12 hoặc 3 giây".
    fn describe(self) -> String {
        let time = format!("{} giây", trim_float(self.seconds));
        match (self.use_depth, self.use_time) {
            (true, true) => format!("độ sâu {} hoặc {time}, tuỳ cái nào đến trước", self.depth),
            (false, true) => format!("{time} mỗi nước"),
            _ => format!("độ sâu {}", self.depth),
        }
    }
}

/// 3.0 → "3", 1.5 → "1.5".
fn trim_float(x: f32) -> String {
    let s = format!("{x:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SearchKind {
    /// Máy tìm nước để đi.
    Play,
    /// Phân tích liên tục: `go infinite`, hoặc với engine không in `info` dần
    /// (PikaRust) thì chạy `go depth 1, 2, 3...` nối tiếp nhau.
    Analysis,
    /// Chấm điểm từng nước trong cửa sổ "Duyệt các nước" (`searchmoves`).
    Survey,
    /// Chấm điểm ván: đánh giá thế cờ sau từng nước trong nhật ký.
    Review,
}

/// Độ sâu tối đa khi phân tích bằng cách tăng dần độ sâu.
const MAX_ANALYSIS_DEPTH: u32 = 64;

/// Lượt tìm đang chạy trong engine.
/// Lượt tìm cần chạy: (loại, giới hạn, nước cho searchmoves, thế cờ cần tìm, bên đi ở thế đó).
type Wanted = (SearchKind, Limit, Option<String>, Vec<String>, Side);

struct Search {
    kind: SearchKind,
    /// Thế cờ lúc bắt đầu tìm (danh sách nước UCI).
    key: Vec<String>,
    turn: Side,
    limit: Limit,
    /// Số phương án đã xin (MultiPV).
    lines: u32,
    /// Nước duy nhất được xét ở gốc (`searchmoves`), dùng cho Survey.
    target: Option<String>,
    /// Dòng `info` gần nhất của lượt tìm này.
    last_info: Option<Info>,
    stop_sent: bool,
}

/// Trạng thái khi đang xếp cờ.
struct Setup {
    board: Board,
    turn: Side,
    /// Quân đang cầm để đặt lên bàn; `None` là cục tẩy.
    brush: Option<Piece>,
    fen_text: String,
    error: Option<String>,
}

impl Setup {
    fn new(board: Board, turn: Side) -> Setup {
        let fen_text = board.to_fen(turn);
        Setup {
            board,
            turn,
            brush: Some(Piece { side: Side::Red, kind: Kind::Chariot }),
            fen_text,
            error: None,
        }
    }

    /// Gọi sau mỗi thay đổi trên bàn xếp.
    fn changed(&mut self) {
        self.fen_text = self.board.to_fen(self.turn);
        self.error = None;
    }

    fn place(&mut self, pos: Pos) {
        let new = match self.brush {
            // Bấm lại đúng quân đang cầm thì nhấc quân đó ra.
            Some(p) if self.board.get(pos) == Some(p) => None,
            Some(p) => {
                // Mỗi bên chỉ có một tướng: đặt tướng mới thì nhấc tướng cũ.
                if p.kind == Kind::General
                    && let Some(old) = self.board.find_general(p.side)
                {
                    self.board.set(old, None);
                }
                Some(p)
            }
            None => None,
        };
        self.board.set(pos, new);
        self.changed();
    }
}

/// Đánh giá mới nhất của engine, quy về góc nhìn bên Đỏ.
struct Eval {
    depth: u32,
    score: Score,
    pv: Vec<String>,
    /// Kết quả của lượt máy tự tính nước để đi (có thể bị ẩn với người chơi).
    from_play: bool,
}

/// Thao tác với file kỳ phổ cần xác nhận khi kỳ phổ đang có thay đổi chưa lưu.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KyphoFileAction {
    NewInitial,
    NewCurrent,
    Open,
}

pub struct App {
    /// Phần đang mở ở nửa dưới khung nhật ký.
    tool: Tool,
    /// Kỳ phổ đang soạn / xem.
    kypho: Kypho,
    /// Thế cờ trên bàn (và có trong kỳ phổ không) ở lần dò gần nhất, xem `follow_kypho`.
    kypho_followed: Option<(Vec<String>, bool)>,
    kypho_notes_open: bool,
    /// Nước xa nhất trên đường đang xem của kỳ phổ, để nút ▶ đi lại đúng đường vừa lùi.
    kypho_ahead: Option<KNodeId>,
    kypho_path: Option<std::path::PathBuf>,
    kypho_status: Option<String>,
    kypho_confirm: Option<KyphoFileAction>,
    /// Phương án đang mở khung tiêu đề + ghi chú.
    kypho_expanded: Option<KNodeId>,
    /// Ẩn đánh giá / biến chính của các lượt máy tự tính nước (để người chơi không thấy).
    hide_engine_eval: bool,
    /// Thư viện cờ trên mạng (chessdb.cn).
    book: CloudBook,
    /// Có dùng thư viện cờ không (tắt thì không gọi mạng).
    book_enabled: bool,
    /// Máy đi theo thư viện khi cầm bên Đỏ / bên Đen (rồi mới tới engine).
    book_red: bool,
    book_black: bool,
    /// Vẽ mũi tên nước đầu tiên của thư viện.
    book_hint: bool,
    /// Thế cờ mà thư viện không có nước nào: để engine tự tìm.
    book_skip: Option<Vec<String>>,
    /// Đang chờ thư viện trả lời cho nước máy đi.
    book_waiting: bool,
    /// Cần nới cửa sổ ở khung hình đầu tiên.
    fit_window: bool,
    /// Thế cờ đang xem: thế xuất phát + các nước trên đường tới `cursor`.
    game: Game,
    /// Mọi nhánh đã đi trong ván.
    tree: MoveTree,
    /// Các chỗ rẽ đang ẩn nhánh phụ trong nhật ký.
    folded: Folded,
    /// Nước đang xem trong `tree` (`None` = thế xuất phát).
    cursor: Option<NodeId>,
    /// Cho máy đi tiếp dù đang xem lại giữa ván (sẽ tạo nhánh mới).
    engine_go_here: bool,
    selected: Option<Pos>,
    targets: Vec<Pos>,
    flipped: bool,
    /// Có font chữ Hán trong hệ thống hay không.
    has_cjk: bool,
    use_hanzi: bool,
    sounds: Sounds,
    scroll_log_to_end: bool,

    /// Máy cầm bên Đỏ / bên Đen.
    engine_red: bool,
    engine_black: bool,
    level: Level,
    engine: Option<Engine>,
    engine_path: String,
    engine_status: String,
    search: Option<Search>,
    /// Đang tick gợi ý: phân tích liên tục thế đang xem.
    analyze: bool,
    /// Số phương án gợi ý (0 - 3).
    hints: u32,
    analysis: Option<Analysis>,
    /// Độ sâu phân tích sâu nhất đã xong cho một thế cờ (khi tăng dần độ sâu).
    analysis_done: Option<(Vec<String>, u32)>,
    /// Nước vừa bấm chọn trong một danh sách: chỉ vẽ mũi tên của nước này.
    hint: Option<Move>,

    /// Duyệt và chấm điểm mọi nước của thế cờ.
    survey: Option<Survey>,
    survey_shallow: u32,
    survey_deep: u32,

    /// Biên bản ván đấu (lưu cùng file ván cờ).
    info: GameInfo,
    info_open: bool,

    /// Chấm điểm ván (điểm hiện sau từng nước trong nhật ký).
    review: Option<Review>,
    review_depth: u32,
    eval: Option<Eval>,

    /// Threads/Hash đang dùng.
    options: Options,
    /// Tuỳ chọn mới chờ gửi cho engine khi nó rảnh.
    pending_options: Option<Options>,
    settings_open: bool,
    /// Bản nháp đang chỉnh trong cửa sổ cài đặt.
    settings_draft: Options,
    settings_msg: Option<String>,

    setup: Option<Setup>,
    current_file: Option<std::path::PathBuf>,
    /// Thông báo ngắn về lưu/mở file.
    file_status: Option<String>,

    /// Chơi trên Ziga và tự lưu ván.
    ziga: Ziga,
    /// Ván Ziga đang nằm trên bàn (số nước, biên bản lúc mở), để biết người dùng có thêm gì chưa.
    ziga_shown: Option<(usize, GameInfo)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let has_cjk = crate::fonts::install_cjk_font(&cc.egui_ctx);
        let default_path = engine::find_default_path();
        let options = cc
            .storage
            .and_then(|s| s.get_string(OPTIONS_KEY))
            .map(|s| Options::from_config(&s))
            .unwrap_or_default();
        // eframe nhớ kích thước cửa sổ cũ (hẹp hơn); lần đầu chạy bố cục mới thì nới ra.
        let fit_window = cc.storage.and_then(|s| s.get_string(LAYOUT_KEY)).is_none();
        let book_cfg = cc.storage.and_then(|s| s.get_string(BOOK_KEY)).unwrap_or_default();
        let repaint_ctx = cc.egui_ctx.clone();
        let hints_cfg = cc.storage.and_then(|s| s.get_string(HINTS_KEY)).unwrap_or_default();
        let mut app = App {
            tool: {
                let saved = cc.storage.and_then(|s| s.get_string(TOOL_KEY)).unwrap_or_default();
                Tool::ALL.iter().map(|t| t.0).find(|t| t.config() == saved).unwrap_or(Tool::Survey)
            },
            kypho: Kypho::new(Board::initial(), Side::Red),
            kypho_followed: None,
            kypho_notes_open: false,
            kypho_ahead: None,
            kypho_path: None,
            kypho_status: None,
            kypho_confirm: None,
            kypho_expanded: None,
            hide_engine_eval: cc.storage.and_then(|s| s.get_string(HIDE_EVAL_KEY)).as_deref() == Some("1"),
            book: CloudBook::new(move || repaint_ctx.request_repaint()),
            book_enabled: book_cfg.split_whitespace().any(|w| w == "on"),
            book_red: book_cfg.contains("red"),
            book_black: book_cfg.contains("black"),
            book_hint: book_cfg.contains("hint"),
            book_skip: None,
            book_waiting: false,
            fit_window,
            options,
            pending_options: None,
            settings_open: false,
            settings_draft: options,
            settings_msg: None,
            game: Game::default(),
            tree: MoveTree::default(),
            folded: Folded::new(),
            cursor: None,
            engine_go_here: false,
            selected: None,
            targets: Vec::new(),
            flipped: false,
            has_cjk,
            use_hanzi: has_cjk,
            sounds: Sounds::new(
                cc.storage.and_then(|s| s.get_string(SOUND_KEY)).map(|s| Volume::from_config(&s)).unwrap_or_default(),
                cc.egui_ctx.clone(),
            ),
            scroll_log_to_end: false,
            engine_red: false,
            engine_black: true,
            level: cc
                .storage
                .and_then(|s| s.get_string(LEVEL_KEY))
                .map(|s| Level::from_config(&s))
                .unwrap_or_default(),
            engine: None,
            engine_path: default_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            engine_status: String::from("Chưa kết nối engine"),
            search: None,
            analyze: hints_cfg.split_whitespace().any(|w| w == "on"),
            hints: hints_cfg.split_whitespace().find_map(|w| w.parse().ok()).unwrap_or(analysis::MAX_LINES).min(analysis::MAX_LINES),
            analysis: None,
            analysis_done: None,
            hint: None,
            survey: None,
            survey_shallow: survey::DEFAULT_SHALLOW,
            survey_deep: survey::DEFAULT_DEEP,
            info: GameInfo::default(),
            info_open: false,
            review: None,
            review_depth: review::DEFAULT_DEPTH,
            eval: None,
            setup: None,
            current_file: None,
            file_status: None,
            ziga: Ziga::new(
                cc.storage
                    .and_then(|s| s.get_string(ZIGA_DIR_KEY))
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(ziga::default_dir),
                cc.storage.and_then(|s| s.get_string(ZIGA_WATCHED_KEY)).as_deref() == Some("1"),
            ),
            ziga_shown: None,
        };
        if default_path.is_some() {
            app.connect_engine(&cc.egui_ctx);
        } else {
            app.engine_status =
                "Không tìm thấy engine (PikaRust/Pikafish). Mở \"Đường dẫn engine\" để chọn file.".to_string();
            app.stop_playing();
        }
        app
    }

    fn connect_engine(&mut self, ctx: &egui::Context) {
        self.disconnect_engine();
        let ctx = ctx.clone();
        let path = std::path::PathBuf::from(self.engine_path.trim());
        self.pending_options = None;
        // Điểm đánh giá cũ là của engine trước, không còn đúng nữa.
        self.eval = None;
        match Engine::start(&path, self.options, move || ctx.request_repaint()) {
            Ok(e) => {
                self.engine = Some(e);
                self.engine_status = "Đang khởi động engine...".to_string();
            }
            Err(err) => self.engine_status = err,
        }
    }

    /// Mở hộp thoại chọn file engine; chọn xong thì kết nối luôn.
    fn pick_engine(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new().set_title("Chọn engine cờ tướng (UCI)");
        if cfg!(target_os = "windows") {
            dialog = dialog
                .add_filter("Chương trình", &["exe"])
                .add_filter("Tất cả file", &["*"]);
        }
        // Mở ở thư mục của engine hiện tại, nếu không thì thư mục dự án.
        let current = std::path::PathBuf::from(self.engine_path.trim());
        let start_dir = current
            .parent()
            .filter(|d| d.is_dir())
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        dialog = dialog.set_directory(start_dir);
        if let Some(path) = dialog.pick_file() {
            self.engine_path = path.display().to_string();
            self.connect_engine(ctx);
        }
    }

    fn disconnect_engine(&mut self) {
        self.engine = None;
        self.search = None;
        self.analysis_done = None;
        self.analysis = None;
        self.engine_status = String::from("Chưa kết nối engine");
    }

    /// Gọi sau mỗi lần thế cờ thay đổi.
    fn on_position_changed(&mut self) {
        self.clear_selection();
        self.hint = None;
        self.scroll_log_to_end = true;
        self.engine_go_here = false;
        // Nước đang xem nằm trong nhánh phụ bị ẩn thì hiện nhánh đó ra.
        if !self.folded.is_empty() {
            for id in self.tree.path(self.cursor) {
                if !self.tree.is_main_child(id) {
                    self.folded.remove(&self.tree.node(id).parent);
                }
            }
        }
    }

    /// Đang ở cuối một nhánh (không phải đang xem lại giữa ván).
    fn at_line_end(&self) -> bool {
        self.tree.is_leaf(self.cursor)
    }

    /// Máy có được đi ở thế cờ đang xem không. Khi đang xem lại giữa ván thì máy
    /// chờ, trừ khi người dùng bấm "Cho máy đi từ đây".
    fn engine_to_move(&self) -> bool {
        self.engine_plays(self.game.turn) && (self.at_line_end() || self.engine_go_here)
    }

    fn engine_plays(&self, side: Side) -> bool {
        match side {
            Side::Red => self.engine_red,
            Side::Black => self.engine_black,
        }
    }

    fn set_engine_plays(&mut self, side: Side, on: bool) {
        match side {
            Side::Red => self.engine_red = on,
            Side::Black => self.engine_black = on,
        }
        self.clear_selection();
        // Tick giữa ván (đang xem lại) nghĩa là muốn máy đi từ đúng chỗ này.
        self.engine_go_here = on && self.game.turn == side;
        // Máy cầm mỗi bên Đỏ thì xoay bàn cho người chơi ngồi phía dưới. Bỏ tick hết thì giữ nguyên.
        if self.engine_red || self.engine_black {
            self.flipped = self.engine_red && !self.engine_black;
        }
    }

    /// Trả bàn cờ về cho người (giữ nguyên chiều bàn cờ).
    fn stop_playing(&mut self) {
        self.engine_red = false;
        self.engine_black = false;
    }

    fn follows_book(&self, side: Side) -> bool {
        match side {
            Side::Red => self.book_red,
            Side::Black => self.book_black,
        }
    }

    /// Tới lượt máy: nếu bên này đi theo thư viện thì hỏi thư viện trước.
    /// Trả `true` nếu đã đi nước theo thư viện hoặc đang chờ thư viện trả lời
    /// (khi đó engine chưa tìm). Thư viện không có nước nào thì để engine đi.
    fn try_book_move(&mut self, key: &[String]) -> bool {
        if !self.book_enabled
            || self.engine.is_none()
            || self.setup.is_some()
            || self.pending_options.is_some()
            || self.game.status != Status::Playing
            || !self.follows_book(self.game.turn)
            || self.book_skip.as_deref() == Some(key)
        {
            return false;
        }
        let fen = self.game.fen();
        let entry = self.book.lookup(&fen);
        let book_move = match entry {
            Entry::Pending(_) if !cloudbook::timed_out(entry) => {
                self.book_waiting = true;
                return true;
            }
            Entry::Pending(_) => None,
            Entry::Done(result) => result.first().and_then(|m| Move::from_uci(&m.uci)),
        };
        if let Some(mv) = book_move
            && self.play_move(mv)
        {
            return true;
        }
        // Thư viện không có nước (hoặc lỗi mạng, hết thời gian chờ): engine tự tìm.
        self.book_skip = Some(key.to_vec());
        false
    }

    /// Danh sách nước của thư viện cờ cho thế đang xem, và hai ô tick cho máy đi theo thư viện.
    fn book_panel(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.book_enabled, "Tra chessdb.cn").on_hover_text(
            "Tick để tra thư viện cờ trên mạng (cần kết nối mạng): thế cờ đang xem được gửi tới chessdb.cn. \
             Bỏ tick thì app không gọi mạng và máy không đi theo thư viện.",
        );
        if !self.book_enabled {
            ui.label(egui::RichText::new("Tick để hỏi thư viện cờ trên mạng.").small().weak());
            return;
        }
        ui.checkbox(&mut self.book_hint, egui::RichText::new("Gợi ý nước đầu tiên").color(BOOK_TEXT))
            .on_hover_text("Vẽ mũi tên tím cho nước đứng đầu danh sách, đi tới thế nào vẽ thế đó");
        ui.horizontal(|ui| {
            ui.label("Máy đi theo thư viện:");
            ui.checkbox(&mut self.book_red, egui::RichText::new("Đỏ").color(RED));
            ui.checkbox(&mut self.book_black, "Đen");
        })
        .response
        .on_hover_text(
            "Khi máy cầm bên được tick, máy đi nước đầu tiên trong danh sách của thư viện; \
             thư viện không có thế cờ này thì engine tự tìm",
        );
        {
                let fen = self.game.fen();
                let turn = self.game.turn;
                if self.game.status != Status::Playing {
                    ui.label(egui::RichText::new("Ván cờ đã kết thúc.").small().weak());
                    return;
                }
                let mut retry = false;
                let mut clicked = None;
                let mut play = None;
                match self.book.lookup(&fen) {
                    Entry::Pending(_) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(egui::RichText::new("Đang hỏi thư viện…").small());
                        });
                    }
                    Entry::Done(BookResult::Unknown) => {
                        ui.label(egui::RichText::new("Thế cờ này chưa có trong thư viện.").small().weak());
                    }
                    Entry::Done(BookResult::NoMoves(why)) => {
                        ui.label(egui::RichText::new(format!("Thư viện: {why}")).small().weak());
                    }
                    Entry::Done(BookResult::Error(e)) => {
                        ui.label(
                            egui::RichText::new(format!("Không hỏi được thư viện: {e}"))
                                .small()
                                .color(ui.visuals().warn_fg_color),
                        );
                        retry = ui.small_button("Thử lại").clicked();
                    }
                    Entry::Done(BookResult::Moves(moves)) => {
                        // Nước đầu tiên: nước máy sẽ đi khi tick theo thư viện.
                        let best = moves.first().map(|m| m.uci.clone());
                        ui.label(
                            egui::RichText::new(format!(
                                "{} nước. Điểm theo bên Đỏ, % thắng của bên đi. Bấm để xem mũi tên, bấm đúp để đi.",
                                moves.len()
                            ))
                            .small()
                            .weak(),
                        );
                        egui::ScrollArea::vertical()
                            .id_salt("book_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                egui::Grid::new("book_grid").num_columns(4).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                                    for h in ["Nước", "Điểm", "Thắng", "Ghi chú"] {
                                        ui.label(egui::RichText::new(h).small().strong());
                                    }
                                    ui.end_row();
                                    for m in moves {
                                        let Some(mv) = Move::from_uci(&m.uci) else { continue };
                                        let mut text = egui::RichText::new(self.game.board.notation(mv)).monospace();
                                        if best.as_deref() == Some(m.uci.as_str()) {
                                            text = text.strong().color(HINT);
                                        }
                                        let r = ui.selectable_label(self.hint == Some(mv), text);
                                        if r.double_clicked() {
                                            play = Some(mv);
                                        } else if r.clicked() {
                                            clicked = Some(mv);
                                        }
                                        ui.label(egui::RichText::new(book_score(m.score, turn)).monospace().small());
                                        ui.label(
                                            egui::RichText::new(m.winrate.map_or(String::new(), |w| format!("{w:.1}%")))
                                                .monospace()
                                                .small(),
                                        );
                                        ui.label(egui::RichText::new(&m.note).small().weak());
                                        ui.end_row();
                                    }
                                });
                            });
                    }
                }
                if retry {
                    self.book.retry(&fen);
                }
                if let Some(mv) = clicked {
                    self.hint = if self.hint == Some(mv) { None } else { Some(mv) };
                }
                if let Some(mv) = play
                    && !self.engine_to_move()
                {
                    self.play_move(mv);
                }
        }
    }

    /// Mũi tên của thư viện cờ, nếu đang tick gợi ý. Đang chọn riêng một nước, tới lượt máy,
    /// hay đang đánh trên Ziga thì không vẽ.
    fn book_arrow(&mut self) -> Option<Move> {
        if !self.book_enabled
            || !self.book_hint
            || self.hint.is_some()
            || self.game.status != Status::Playing
            || self.engine_to_move()
            || self.ziga.playing()
        {
            return None;
        }
        let Entry::Done(BookResult::Moves(moves)) = self.book.lookup(&self.game.fen()) else { return None };
        let mv = Move::from_uci(&moves.first()?.uci)?;
        self.game.legal_moves_from(mv.from).contains(&mv.to).then_some(mv)
    }

    /// Kết quả phân tích của đúng thế đang xem, nếu đang tick gợi ý.
    fn current_analysis(&self) -> Option<&Analysis> {
        if !self.analyze || self.ziga.playing() {
            return None;
        }
        self.analysis.as_ref().filter(|a| a.key == self.search_key())
    }

    /// Đi một nước ở thế đang xem: nếu nước đó đã có trong cây thì đi theo nhánh cũ,
    /// không thì thêm vào (thành nhánh phụ nếu ở đây đã có nước đi tiếp khác).
    fn play_move(&mut self, mv: Move) -> bool {
        if !self.game.play(mv) {
            return false;
        }
        self.cursor = self.tree.add_last(self.cursor, &self.game);
        self.move_sound();
        self.on_position_changed();
        self.check_engine_game_end();
        true
    }

    /// Tiếng đi hoặc ăn quân của nước vừa tới, rồi thêm ting khi chiếu, tèng teng khi thắng,
    /// tùng tùng khi hoà.
    fn move_sound(&mut self) {
        let Some(rec) = self.game.history.last() else { return };
        let first = if rec.captured.is_some() { Sfx::Capture } else { Sfx::Move };
        let second = match self.game.status {
            Status::Won(_) => Some((Sfx::Mate, 220)),
            Status::Draw => Some((Sfx::Draw, 220)),
            Status::Playing if rec.check => Some((Sfx::Check, 110)),
            Status::Playing => None,
        };
        self.sounds.play(first, 0);
        if let Some((sfx, delay)) = second {
            self.sounds.play(sfx, delay);
        }
    }

    /// Chuyển tới một thế khác trong nhật ký, có tiếng quân nếu chỉ tiến hoặc lùi một nước.
    fn step_to(&mut self, target: Option<NodeId>) {
        let old = self.cursor;
        self.goto(target);
        if target.is_some_and(|id| self.tree.node(id).parent == old) {
            self.move_sound();
        } else if old.is_some_and(|id| self.tree.node(id).parent == target) {
            self.sounds.play(Sfx::Move, 0);
        }
    }

    /// Ván máy đấu máy kết thúc (chiếu bí, hoà hay bị xử theo luật) thì chuyển về chế độ
    /// 2 người và ghi kết quả vào biên bản.
    fn check_engine_game_end(&mut self) {
        if !(self.engine_red && self.engine_black) {
            return;
        }
        let outcome = match self.game.status {
            Status::Playing => return,
            Status::Won(Side::Red) => Outcome::RedWins,
            Status::Won(Side::Black) => Outcome::BlackWins,
            Status::Draw => Outcome::Draw,
        };
        self.stop_playing();
        if self.info.result == Outcome::Unknown {
            self.info.result = outcome;
        }
    }

    /// Chuyển tới thế cờ sau nước `target` (`None` = thế xuất phát).
    fn goto(&mut self, target: Option<NodeId>) {
        // Lùi đúng một nước: dùng luôn bàn cờ đã lưu, khỏi đi lại từ đầu.
        if let Some(id) = self.cursor
            && self.tree.node(id).parent == target
            && self.game.undo()
        {
            self.cursor = target;
            self.eval = None;
            self.on_position_changed();
            return;
        }
        let mut game = Game::from_position(self.game.start_board.clone(), self.game.start_turn);
        for id in self.tree.path(target) {
            let ok = game.replay(self.tree.node(id).mv);
            debug_assert!(ok, "nước trong cây phải hợp lệ");
        }
        self.game = game;
        self.cursor = target;
        self.eval = None;
        self.on_position_changed();
    }

    /// Nhận sự kiện từ engine và quyết định có cần bắt đầu/dừng lượt tìm không.
    fn drive_engine(&mut self) {
        let Some(engine) = self.engine.as_mut() else {
            return;
        };
        let mut events = Vec::new();
        while let Some(ev) = engine.poll() {
            events.push(ev);
        }
        for ev in events {
            self.handle_engine_event(ev);
        }

        let key = self.search_key();
        // Đang đánh với người khác trên Ziga thì engine và thư viện nghỉ (chơi đẹp, và nhẹ máy).
        let resting = self.ziga.playing();
        let engine_to_move = self.engine_to_move() && !resting;
        self.book.poll();
        self.book_waiting = false;
        if engine_to_move && self.try_book_move(&key) {
            return;
        }
        if let Some(r) = &mut self.review {
            r.prepare(&self.tree, &self.game);
        }
        let review_job = self.review.as_ref().and_then(|r| r.job().map(|j| (j.clone(), r.depth)));
        let Some(engine) = self.engine.as_mut() else {
            return;
        };
        // Đổi Threads/Hash chỉ khi engine rảnh (giao thức UCI yêu cầu vậy).
        if let Some(opts) = self.pending_options
            && self.search.is_none()
        {
            engine.set_options(opts);
            self.pending_options = None;
        }
        let turn = self.game.turn;
        let analysis_limit = if engine.flavor.reports_progress() {
            Some(Limit::Infinite)
        } else {
            let next = match &self.analysis_done {
                Some((k, d)) if *k == key => d + 1,
                _ => 1,
            };
            (next <= MAX_ANALYSIS_DEPTH).then_some(Limit::Depth(next))
        };
        let survey_job = self
            .survey
            .as_ref()
            .filter(|sv| sv.key == key)
            .and_then(|sv| sv.next_job(engine.flavor.reports_progress()));
        let playing = self.game.status == Status::Playing;
        let lines_for = |kind| if kind == SearchKind::Analysis { self.hints.max(1) } else { 1 };
        // (loại lượt tìm, giới hạn, nước cho searchmoves, thế cờ cần tìm, bên đi ở thế đó)
        let here = |kind, limit, target| Some((kind, limit, target, key.clone(), turn));
        let wanted: Option<Wanted> =
            if resting || self.pending_options.is_some() || self.setup.is_some() {
                None
            } else if playing && engine_to_move {
                here(SearchKind::Play, self.level.limit(), None)
            } else if let (true, Some((mv, limit))) = (playing, survey_job) {
                here(SearchKind::Survey, limit, Some(mv))
            } else if let Some((job, depth)) = review_job {
                // Chấm điểm ván tìm ở thế cờ của từng nước, không phải thế đang xem.
                Some((SearchKind::Review, Limit::Depth(depth), None, job.key, job.turn))
            } else if playing && self.analyze {
                analysis_limit.and_then(|l| here(SearchKind::Analysis, l, None))
            } else {
                None
            };

        match &mut self.search {
            Some(s) => {
                let still_wanted = wanted.as_ref().map(|w| (w.0, w.2.as_deref(), &w.3))
                    == Some((s.kind, s.target.as_deref(), &s.key))
                    && s.lines == lines_for(s.kind);
                if !still_wanted && !s.stop_sent {
                    engine.stop();
                    s.stop_sent = true;
                }
            }
            None => {
                if let Some((kind, limit, target, key, turn)) = wanted {
                    let lines = lines_for(kind);
                    engine.go(&key[0], &key[1..], limit, target.as_deref(), lines);
                    if kind == SearchKind::Analysis {
                        match &mut self.analysis {
                            Some(a) if a.key == key => a.restart(lines),
                            a => *a = Some(Analysis::new(key.clone(), lines)),
                        }
                    }
                    self.search = Some(Search {
                        kind,
                        key,
                        turn,
                        limit,
                        lines,
                        target,
                        last_info: None,
                        stop_sent: false,
                    });
                }
            }
        }
    }

    /// Khoá nhận diện thế cờ: FEN thế xuất phát + các nước đã đi.
    fn search_key(&self) -> Vec<String> {
        let mut key = vec![self.game.start_fen()];
        key.extend(self.game.uci_moves());
        key
    }

    /// Bắt đầu một ván mới từ đối tượng `Game` có sẵn (ván mới, thế xếp, file mở).
    fn load_game(&mut self, game: Game) {
        // Ván khác: điểm đã chấm và biên bản cũ không còn đúng.
        self.review = None;
        self.info = GameInfo::default();
        self.ziga_shown = None;
        let (tree, cursor) = MoveTree::from_game(&game);
        self.tree = tree;
        self.folded.clear();
        self.cursor = cursor;
        self.game = game;
        self.eval = None;
        self.on_position_changed();
    }

    fn save_game(&mut self) {
        let name = self
            .current_file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.default_file_name());
        let mut dialog = rfd::FileDialog::new()
            .set_title("Lưu ván cờ")
            .add_filter("Ván cờ tướng", &[SAVE_EXT])
            .set_file_name(name);
        if let Some(dir) = self.current_file.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        let Some(mut path) = dialog.save_file() else { return };
        if path.extension().is_none() {
            path.set_extension(SAVE_EXT);
        }
        // Lưu nhánh chứa thế đang xem, đi tiếp theo nhánh chính tới cuối.
        let mut line = Game::from_position(self.game.start_board.clone(), self.game.start_turn);
        for id in self.tree.path(self.tree.line_end(self.cursor)) {
            line.replay(self.tree.node(id).mv);
        }
        let text = self.info.compose(&line.to_save_text());
        self.file_status = Some(match std::fs::write(&path, text) {
            Ok(()) => {
                let msg = format!("Đã lưu: {}", path.display());
                self.current_file = Some(path);
                msg
            }
            Err(e) => format!("Không lưu được: {e}"),
        });
    }

    /// Tên file gợi ý khi lưu lần đầu: "Đỏ-vs-Đen.cotuong" nếu biên bản có tên đấu thủ.
    fn default_file_name(&self) -> String {
        let clean = |s: &str| -> String {
            s.chars()
                .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        let (red, black) = (clean(&self.info.red), clean(&self.info.black));
        if red.is_empty() && black.is_empty() {
            format!("van-co.{SAVE_EXT}")
        } else {
            let or = |s: String| if s.is_empty() { "chua-ro".to_string() } else { s };
            format!("{} - {}.{SAVE_EXT}", or(red), or(black))
        }
    }

    fn open_game(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Mở ván cờ")
            .add_filter("Ván cờ tướng", &[SAVE_EXT, "fen", "txt"])
            .add_filter("Tất cả file", &["*"]);
        if let Some(dir) = self.current_file.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.pick_file() else { return };
        let result = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| {
            let (info, rest) = GameInfo::extract(&text);
            Game::from_save_text(&rest).map(|game| (game, info))
        });
        self.file_status = Some(match result {
            Ok((game, info)) => {
                self.setup = None;
                self.load_game(game);
                self.info = info;
                let msg = format!("Đã mở: {}", path.display());
                self.current_file = Some(path);
                msg
            }
            Err(e) => format!("Không mở được {}: {e}", path.display()),
        });
    }

    fn poll_ziga(&mut self) {
        if self.ziga.poll() && self.board_is_disposable() {
            self.show_ziga_game();
        }
    }

    /// Bàn cờ không có gì để mất: chưa đi nước nào, hoặc là ván Ziga trước chưa bị thêm bớt.
    fn board_is_disposable(&self) -> bool {
        if self.setup.is_some() {
            return false;
        }
        // Số nước trên nhánh duy nhất; có rẽ nhánh thì coi như người dùng đã phân tích thêm.
        let (mut at, mut count) = (None, 0);
        loop {
            match self.tree.children(at) {
                [] => break,
                [next] => {
                    at = Some(*next);
                    count += 1;
                }
                _ => return false,
            }
        }
        match &self.ziga_shown {
            Some((moves, info)) => *moves == count && *info == self.info,
            None => count == 0 && self.info.is_empty() && self.game.start_fen() == Game::default().start_fen(),
        }
    }

    /// Đưa ván Ziga vừa lưu lên bàn cờ để xem lại.
    fn show_ziga_game(&mut self) {
        let Some(last) = self.ziga.last.take() else { return };
        self.setup = None;
        // Trả bàn cờ về cho người, để máy không tự đi tiếp từ cuối ván.
        self.stop_playing();
        self.flipped = last.my_side == Some(Side::Black);
        let moves = last.game.history.len();
        self.load_game(last.game);
        self.info = last.info;
        self.ziga_shown = Some((moves, self.info.clone()));
        self.current_file = (!last.path.as_os_str().is_empty()).then_some(last.path);
    }

    fn ziga_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let open = self.ziga.is_open();
            let label = egui::RichText::new(if open { "Đang mở Ziga" } else { "▶ Chơi trên Ziga" }).strong();
            if ui
                .add_enabled(!open, egui::Button::new(label))
                .on_hover_text("Mở Ziga trong cửa sổ riêng. Hết ván là tự lưu file .cotuong và mở lên đây để xem lại.")
                .clicked()
            {
                let ctx = ui.ctx().clone();
                self.ziga.start(move || ctx.request_repaint());
            }
            if self.ziga.last.is_some() && ui.button("Xem ván vừa chơi").clicked() {
                self.show_ziga_game();
            }
        });
        if !self.ziga.status.0.is_empty() {
            let color = if self.ziga.status.1 { ui.visuals().warn_fg_color } else { HINT };
            ui.label(egui::RichText::new(&self.ziga.status.0).small().color(color));
        }
        if let Some(text) = self.ziga.live_summary() {
            ui.label(egui::RichText::new(text).small());
        }
        egui::CollapsingHeader::new("Tuỳ chọn Ziga").show(ui, |ui| {
            ui.checkbox(&mut self.ziga.save_watched, "Lưu cả ván tôi chỉ vào xem");
            let button = egui::Button::new(egui::RichText::new(format!("📂 {}", self.ziga.dir.display())).small())
                .wrap_mode(egui::TextWrapMode::Truncate);
            if ui.add(button).on_hover_text("Thư mục lưu ván, bấm để đổi").clicked()
                && let Some(dir) = rfd::FileDialog::new().set_title("Thư mục lưu ván Ziga").pick_folder()
            {
                self.ziga.dir = dir;
            }
        });
    }

    fn start_setup(&mut self) {
        self.clear_selection();
        self.hint = None;
        self.setup = Some(Setup::new(self.game.board.clone(), self.game.turn));
    }

    fn setup_panel(&mut self, ui: &mut egui::Ui) {
        let use_hanzi = self.use_hanzi;
        let Some(setup) = self.setup.as_mut() else { return };
        ui.add_space(8.0);
        ui.heading("Xếp cờ");
        ui.label(
            egui::RichText::new("Chọn quân rồi bấm lên bàn cờ. Bấm lại vào quân đó hoặc chuột phải để nhấc ra.")
                .small()
                .weak(),
        );
        ui.add_space(6.0);

        use Kind::*;
        for side in [Side::Red, Side::Black] {
            ui.horizontal(|ui| {
                for kind in [General, Advisor, Elephant, Horse, Chariot, Cannon, Soldier] {
                    let piece = Piece { side, kind };
                    if piece_button(ui, piece, setup.brush == Some(piece), use_hanzi).clicked() {
                        setup.brush = Some(piece);
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            if ui.selectable_label(setup.brush.is_none(), "🗑 Tẩy").clicked() {
                setup.brush = None;
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Bên đi trước:");
            let before = setup.turn;
            ui.radio_value(&mut setup.turn, Side::Red, "Đỏ");
            ui.radio_value(&mut setup.turn, Side::Black, "Đen");
            if setup.turn != before {
                setup.changed();
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Thế ban đầu").clicked() {
                setup.board = Board::initial();
                setup.turn = Side::Red;
                setup.changed();
            }
            if ui.button("Xoá hết").clicked() {
                setup.board = Board::empty();
                setup.changed();
            }
            if ui.button("Lấy thế đang chơi").clicked() {
                setup.board = self.game.board.clone();
                setup.turn = self.game.turn;
                setup.changed();
            }
            if ui
                .button("🔄 Xoay bàn cờ")
                .on_hover_text("Đổi chiều nhìn: quân Đỏ ở dưới / ở trên (chấm đỏ ở góc phải chỉ phía quân Đỏ). Phím F")
                .clicked()
            {
                self.flipped = !self.flipped;
            }
        });

        ui.add_space(6.0);
        ui.label("FEN:");
        ui.add(egui::TextEdit::multiline(&mut setup.fen_text).desired_rows(2).desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            if ui.button("Áp dụng FEN").clicked() {
                match Board::from_fen(&setup.fen_text) {
                    Ok((board, turn)) => {
                        setup.board = board;
                        setup.turn = turn;
                        setup.error = None;
                    }
                    Err(e) => setup.error = Some(e),
                }
            }
            if ui.button("Chép FEN").clicked() {
                ui.ctx().copy_text(setup.board.to_fen(setup.turn));
            }
        });

        if let Some(err) = &setup.error {
            ui.label(egui::RichText::new(err).color(ui.visuals().error_fg_color));
        }
        ui.add_space(8.0);
        let mut start = None;
        let mut cancel = false;
        ui.horizontal(|ui| {
            if ui.button(egui::RichText::new("▶ Bắt đầu chơi").strong()).clicked() {
                match setup.board.validate(setup.turn) {
                    Ok(()) => start = Some(Game::from_position(setup.board.clone(), setup.turn)),
                    Err(e) => setup.error = Some(e),
                }
            }
            if ui.button("Huỷ").clicked() {
                cancel = true;
            }
        });
        if let Some(game) = start {
            self.setup = None;
            self.current_file = None;
            self.load_game(game);
            if self.game.status == Status::Draw {
                self.sounds.play(Sfx::Draw, 0); // xếp ra thế đã hoà sẵn
            }
        } else if cancel {
            self.setup = None;
        }
    }

    fn handle_engine_event(&mut self, ev: Event) {
        match ev {
            Event::Ready(name) => self.engine_status = format!("Đã kết nối: {name}"),
            Event::Info(info) => {
                let key = self.search_key();
                if let Some(s) = &mut self.search
                    && !s.stop_sent
                {
                    if s.kind == SearchKind::Review {
                        s.last_info = Some(info);
                        return;
                    }
                    if s.kind == SearchKind::Survey {
                        // Điểm của riêng một nước: không ghi đè ô đánh giá chung.
                        if let (Some(sv), Some(target)) = (&mut self.survey, &s.target)
                            && sv.key == s.key
                        {
                            sv.live(target, &info, &self.game);
                        }
                        s.last_info = Some(info);
                        return;
                    }
                    if s.kind == SearchKind::Analysis
                        && s.key == key
                        && let Some(a) = &mut self.analysis
                    {
                        a.add(info.clone(), &self.game);
                    }
                    if info.multipv != 1 {
                        return;
                    }
                    let score = if s.turn == Side::Red { info.score } else { info.score.negate() };
                    self.eval = Some(Eval {
                        depth: info.depth,
                        score,
                        pv: self.game.pv_notation(&info.pv),
                        from_play: s.kind == SearchKind::Play,
                    });
                }
            }
            Event::BestMove(mv) => {
                let Some(s) = self.search.take() else { return };
                if s.kind == SearchKind::Review {
                    if !s.stop_sent
                        && let Some(r) = &mut self.review
                    {
                        r.record(&s.key, s.last_info.as_ref());
                    }
                    return;
                }
                if s.stop_sent || s.key != self.search_key() {
                    return; // kết quả của thế cờ cũ
                }
                if s.kind == SearchKind::Survey {
                    if let (Some(sv), Some(target)) = (&mut self.survey, &s.target)
                        && sv.key == s.key
                    {
                        sv.record(target, s.limit, s.last_info.as_ref(), &self.game);
                    }
                    return;
                }
                if s.kind == SearchKind::Analysis
                    && let Some(a) = &mut self.analysis
                {
                    a.flush(&self.game);
                }
                if let (SearchKind::Analysis, Limit::Depth(d)) = (s.kind, s.limit) {
                    // Lượt sau sẽ tìm sâu thêm một nấc.
                    self.analysis_done = Some((s.key.clone(), d));
                }
                let Some(mv) = mv.as_deref().and_then(Move::from_uci) else { return };
                if s.kind == SearchKind::Play && self.engine_to_move() {
                    self.play_move(mv);
                }
            }
            Event::Error(msg) => self.engine_status = format!("Lỗi engine: {msg}"),
            Event::Exited => {
                self.engine = None;
                self.search = None;
                self.engine_status = "Engine đã thoát (kiểm tra file mạng pikafish.nnue)".to_string();
            }
        }
    }

    fn clear_selection(&mut self) {
        self.selected = None;
        self.targets.clear();
    }

    fn new_game(&mut self) {
        self.setup = None;
        self.current_file = None;
        self.load_game(Game::default());
    }

    /// Lùi về nước trước (các nước đã đi vẫn giữ trong cây, đi khác thì thành nhánh mới).
    fn undo(&mut self) {
        let Some(id) = self.cursor else { return };
        let mut target = self.tree.node(id).parent;
        // Khi đánh với máy, lùi luôn nước của máy để trả lượt về cho người.
        if self.engine_plays(self.game.turn.opponent())
            && !self.engine_plays(self.game.turn)
            && let Some(p) = target
        {
            target = self.tree.node(p).parent;
        }
        self.goto(target);
        self.sounds.play(Sfx::Move, 0);
    }

    fn on_click(&mut self, pos: Pos) {
        if self.engine_to_move() {
            return; // đang tới lượt máy
        }
        if let Some(from) = self.selected
            && self.targets.contains(&pos)
        {
            self.play_move(Move { from, to: pos });
            return;
        }
        match self.game.board.get(pos) {
            Some(p) if p.side == self.game.turn && self.selected != Some(pos) => {
                self.selected = Some(pos);
                self.targets = self.game.legal_moves_from(pos);
            }
            _ => self.clear_selection(),
        }
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        if self.setup.is_some() {
            self.setup_panel(ui);
            return;
        }
        ui.add_space(8.0);
        ui.heading("Cờ tướng");
        ui.add_space(6.0);

        // (nội dung, bên quyết định màu chữ)
        let (text, color) = match self.game.status {
            Status::Playing => {
                let mut s = format!("Lượt: {}", self.game.turn.name());
                if self.game.in_check() {
                    s.push_str("  (đang bị chiếu!)");
                }
                (s, self.game.turn)
            }
            Status::Won(side) => {
                let mut s = format!("{} thắng!", side.name());
                if let Some(ruling) = self.game.ruling() {
                    s.push_str(&format!(" ({ruling})"));
                }
                (s, side)
            }
            Status::Draw => {
                let reason = self.game.ruling().map_or(String::new(), |r| format!(" ({r})"));
                (format!("Hoà!{reason}"), Side::Red)
            }
        };
        // Chữ bên Đen dùng màu chữ sáng của giao diện (màu quân đen không đọc được trên nền tối).
        let color = match (self.game.status, color) {
            (Status::Draw, _) => HINT,
            (_, Side::Red) => side_color(Side::Red),
            (_, Side::Black) => ui.visuals().strong_text_color(),
        };
        ui.label(egui::RichText::new(text).size(18.0).strong().color(color));
        // Sắp bị xử chiếu mãi / bắt mãi, hoặc thế cờ sắp lặp đủ số lần để hoà.
        if let Some(warning) = self.game.warning() {
            let msg = format!("⚠ {warning}.");
            ui.label(egui::RichText::new(msg).strong().color(Color32::from_rgb(235, 140, 30)));
        }
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            if ui.button("Ván mới").clicked() {
                self.new_game();
            }
            if ui.button("Xếp cờ").clicked() {
                self.start_setup();
            }
            if ui.button("Chép FEN").on_hover_text("Chép FEN thế cờ hiện tại").clicked() {
                ui.ctx().copy_text(self.game.fen());
                self.file_status = Some("Đã chép FEN vào clipboard".to_string());
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Mở…").clicked() {
                self.open_game();
            }
            if ui.button("Lưu…").clicked() {
                self.save_game();
            }
            if ui.button("Xoay bàn cờ").clicked() {
                self.flipped = !self.flipped;
            }
        });
        if let Some(msg) = &self.file_status {
            ui.label(egui::RichText::new(msg).small().weak());
        }
        ui.add_enabled(
            self.has_cjk,
            egui::Checkbox::new(&mut self.use_hanzi, "Hiện chữ Hán trên quân"),
        )
        .on_disabled_hover_text("Không tìm thấy font chữ Hán (ví dụ Noto Sans CJK) trong hệ thống");
        ui.label(
            egui::RichText::new("Phím tắt: Ctrl+Z đi lại, ←/→ xem nước trước/sau, Ctrl+S lưu, Ctrl+O mở, N ván mới, F xoay bàn, H gợi ý")
                .small()
                .weak(),
        );

        ui.separator();
        self.sound_panel(ui);
        ui.separator();
        self.ziga_panel(ui);
        ui.separator();
        if self.ziga.playing() {
            ui.label("Engine và thư viện cờ tạm nghỉ tới khi xong ván Ziga.");
            return;
        }
        self.engine_panel(ui);
    }

    /// Hai thanh âm lượng: nhạc nền và hiệu ứng.
    fn sound_panel(&mut self, ui: &mut egui::Ui) {
        fn slider(ui: &mut egui::Ui, label: &str, level: &mut u8) -> egui::Response {
            ui.label(label);
            let r = ui.add(egui::Slider::new(level, 0..=100).show_value(false));
            ui.label(egui::RichText::new(if *level > 0 { format!("{level}%") } else { "Tắt".into() }).small().weak());
            ui.end_row();
            r
        }
        let (music, effects) = egui::Grid::new("sound")
            .num_columns(3)
            .show(ui, |ui| {
                let volume = &mut self.sounds.volume;
                (slider(ui, "Nhạc nền", &mut volume.music), slider(ui, "Hiệu ứng", &mut volume.effects))
            })
            .inner;
        if music.changed() || effects.changed() {
            self.sounds.error = None; // thử mở loa lại
        }
        // Cho nghe thử mức vừa chọn: khi thả chuột, hoặc khi chỉnh bằng phím.
        if effects.drag_stopped() || (effects.changed() && !effects.dragged()) {
            self.sounds.play(Sfx::Move, 0);
        }
        if let Some(e) = &self.sounds.error {
            ui.label(egui::RichText::new(format!("Không mở được loa: {e}")).small().color(ui.visuals().warn_fg_color));
        }
    }

    /// Nửa dưới khung nhật ký: duyệt nước đi, kỳ phổ, thư viện cờ.
    fn tool_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (tool, label) in Tool::ALL {
                ui.selectable_value(&mut self.tool, tool, egui::RichText::new(label).strong());
            }
        });
        ui.separator();
        if self.ziga.playing() {
            ui.label("Tạm nghỉ tới khi xong ván Ziga.");
            return;
        }
        match self.tool {
            Tool::Survey => self.survey_ui(ui),
            Tool::Kypho => self.kypho_ui(ui),
            Tool::Book => self.book_panel(ui),
        }
    }

    /// Nhật ký nước đi dạng cây: dòng FEN xuất phát, nhánh chính, các nhánh phụ thụt lề.
    /// Bấm vào một nước để xem lại thế cờ sau nước đó.
    fn move_log(&mut self, ui: &mut egui::Ui) {
        // Chữ trong khung nhật ký to hơn phần còn lại 2 cỡ.
        for font in ui.style_mut().text_styles.values_mut() {
            font.size += 2.0;
        }
        #[derive(Clone, Copy)]
        enum Action {
            Goto(Option<NodeId>),
            Delete(NodeId),
            Promote(NodeId),
            EngineHere,
            ReviewStart,
            ReviewStop,
            ReviewClear,
            Fold(Option<NodeId>),
            FoldAll(bool),
        }
        let mut action = None;

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Nhật ký nước đi").strong().heading()).on_hover_text(
                "+ tiến   - lui   = ngang   (+/-/2,3,4 trước tên quân: quân trước/sau/giữa cùng cột)\n\
                 * ăn quân   ' chiếu   \" chiếu bí / hết đường đi",
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let end = self.tree.line_end(self.cursor);
                let next = self.tree.children(self.cursor).first().copied();
                let prev = self.cursor.map(|id| self.tree.node(id).parent);
                if ui.add_enabled(end != self.cursor, egui::Button::new("⏭")).on_hover_text("Tới cuối nhánh (End)").clicked() {
                    action = Some(Action::Goto(end));
                }
                if ui.add_enabled(next.is_some(), egui::Button::new("▶")).on_hover_text("Nước sau (→)").clicked() {
                    action = Some(Action::Goto(next));
                }
                if ui.add_enabled(prev.is_some(), egui::Button::new("◀")).on_hover_text("Nước trước (←)").clicked() {
                    action = prev.map(Action::Goto);
                }
                if ui.add_enabled(self.cursor.is_some(), egui::Button::new("⏮")).on_hover_text("Về thế xuất phát (Home)").clicked() {
                    action = Some(Action::Goto(None));
                }
            });
        });
        let branches = self.tree.branch_points();
        ui.horizontal_wrapped(|ui| {
            // Biên bản ván đấu.
            if ui
                .button("📝 Biên bản")
                .on_hover_text("Ngày giờ, giải đấu, đấu thủ, kết quả, ghi chú (lưu cùng file ván cờ)")
                .clicked()
            {
                if self.info.date.is_empty() && self.info.time.is_empty() {
                    self.info.fill_now();
                }
                self.info_open = true;
            }
            let running = self.review.as_ref().is_some_and(|r| r.running);
            if running {
                if ui.button("⏸ Dừng chấm").clicked() {
                    action = Some(Action::ReviewStop);
                }
            } else if ui
                .add_enabled(self.engine.is_some(), egui::Button::new("⚖ Chấm điểm"))
                .on_hover_text(
                    "Chấm điểm ván: engine đánh giá thế cờ sau từng nước (cả các nhánh) ở độ sâu đã chọn; \
                     lần sau chỉ chấm các nước chưa có điểm",
                )
                .on_disabled_hover_text("Chưa kết nối engine")
                .clicked()
            {
                action = Some(Action::ReviewStart);
            }
            ui.add_enabled(
                !running,
                egui::DragValue::new(&mut self.review_depth).range(1..=40),
            )
            .on_hover_text("Độ sâu chấm điểm");
            if self.review.is_some()
                && !running
                && ui.small_button("✕").on_hover_text("Xoá điểm đã chấm").clicked()
            {
                action = Some(Action::ReviewClear);
            }
            // Hiện / ẩn mọi nhánh phụ. Còn nhánh nào đang hiện thì nút là "ẩn".
            if !branches.is_empty() {
                let any_shown = branches.iter().any(|at| !self.folded.contains(at));
                let label = if any_shown { "▼ Ẩn nhánh phụ" } else { "▶ Hiện nhánh phụ" };
                if ui.button(label).on_hover_text("Ẩn / hiện tất cả các nhánh phụ trong nhật ký").clicked() {
                    action = Some(Action::FoldAll(any_shown));
                }
            }
        });
        if !self.info.is_empty() {
            let summary = self.info.summary();
            if !summary.is_empty() {
                ui.label(egui::RichText::new(summary).small().weak());
            }
        }
        if let Some(r) = &self.review {
            if r.running {
                ui.add(
                    egui::ProgressBar::new(r.done as f32 / r.total.max(1) as f32)
                        .desired_height(6.0)
                        .fill(HINT),
                );
                ui.label(
                    egui::RichText::new(format!("Đang chấm {}/{} thế cờ (độ sâu {})", r.done, r.total, r.depth))
                        .small()
                        .weak(),
                );
            } else {
                ui.label(
                    egui::RichText::new(format!(
                        "Điểm theo bên Đỏ, độ sâu {}.  ?! đáng ngờ  ? sai  ?? hỏng nặng",
                        r.depth
                    ))
                    .small()
                    .weak(),
                );
            }
        }
        if !self.at_line_end() {
            ui.label(
                egui::RichText::new("Đang xem lại: đi một nước khác để tạo nhánh mới.")
                    .small()
                    .color(LAST_MOVE),
            );
            if self.engine_plays(self.game.turn)
                && self.game.status == Status::Playing
                && !self.engine_go_here
                && self.engine.is_some()
                && ui.small_button("Cho máy đi từ đây").clicked()
            {
                action = Some(Action::EngineHere);
            }
        }
        ui.add_space(4.0);

        let scroll_to_current = std::mem::take(&mut self.scroll_log_to_end);
        let rows = self.tree.rows(&self.folded);
        let cursor = self.cursor;
        let weak = ui.visuals().weak_text_color();
        let strong = ui.visuals().strong_text_color();
        let reviewing = self.review.is_some();
        // Ván hoà vì lặp thế cờ: tô tím các nước cùng ra thế cờ đó.
        let repeats = self.tree.drawn_repeats(cursor);
        let purple = if ui.visuals().dark_mode { Color32::from_rgb(203, 149, 255) } else { Color32::from_rgb(130, 50, 200) };
        // Mỗi dòng (nhánh chính lẫn nhánh phụ): số | nước Đỏ | ô điểm | số | nước Đen | ô điểm. Mỗi nước
        // của mỗi bên một số riêng; chỗ rẽ nhánh ghi như 10(2): nước 10, phương án 2.
        // Nhánh phụ thụt vào `INDENT` mỗi cấp; lồng sâu quá bề rộng khung thì cuộn ngang.
        // Ô điểm luôn được chừa sẵn (trống khi chưa chấm), nên chấm điểm xong các cột
        // không dịch chuyển. Ô nước đủ cho ký hiệu dài nhất (ví dụ `+p1+1*'`).
        let (num_w, move_w) = (34.0, 76.0);
        // Phần còn lại (trừ thanh cuộn và khoảng cách giữa các ô) chia cho hai ô điểm.
        let free = ui.available_width() - 16.0 - 5.0 * 4.0 - 2.0 * (num_w + move_w);
        let score_w = (free / 2.0).clamp(40.0, 80.0);
        const ROW_H: f32 = 24.0;
        const INDENT: f32 = 20.0;
        // Ô điểm hiện sau một nước (hoặc sau dòng FEN).
        let score_cell = |ui: &mut egui::Ui, node: Option<NodeId>| {
            let Some(r) = &self.review else {
                // Chưa chấm: vẫn chừa chỗ cho điểm.
                left_cell(ui, score_w, ROW_H, |_| {});
                return;
            };
            let (text, color, tip) = if let Some(mark) = r.marks.get(&node) {
                let s = match *mark {
                    Mark::Score(sc) => format_score(Some(sc), Side::Red),
                    Mark::Won(Side::Red) => "Đỏ thắng".to_string(),
                    Mark::Won(Side::Black) => "Đen thắng".to_string(),
                };
                let verdict = node.and_then(|id| {
                    r.verdict(&self.tree, id, self.tree.node(id).side)
                });
                match verdict {
                    Some((v, loss)) => (
                        format!("{s}{}", v.symbol()),
                        match v {
                            review::Verdict::Dubious => Color32::from_rgb(220, 160, 0),
                            review::Verdict::Mistake => Color32::from_rgb(235, 110, 30),
                            review::Verdict::Blunder => Color32::from_rgb(225, 45, 45),
                        },
                        Some(format!("Mất {:.2} điểm so với thế trước", loss as f32 / 100.0)),
                    ),
                    None => (s, weak, None),
                }
            } else if r.current() == Some(node) {
                ("…".to_string(), HINT, None)
            } else {
                (String::new(), weak, None)
            };
            let label = egui::Label::new(egui::RichText::new(text).monospace().small().color(color));
            let resp = left_cell(ui, score_w, ROW_H, |ui| ui.add(label));
            if let Some(tip) = tip {
                resp.on_hover_text(tip);
            }
        };
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Dòng FEN thế xuất phát: bấm để về đầu ván.
                let fen = self.game.start_fen();
                let mut text = egui::RichText::new(format!("FEN: {fen}")).monospace().small();
                if repeats.contains(&None) {
                    text = text.color(purple);
                }
                let r = ui
                    .add(
                        egui::Button::selectable(
                            cursor.is_none(),
                            text,
                        )
                        .wrap_mode(egui::TextWrapMode::Truncate),
                    )
                    .on_hover_text(format!("{fen}\n\nThế cờ xuất phát. Bấm để xem; chuột phải để chép FEN."));
                if r.clicked() {
                    action = Some(Action::Goto(None));
                }
                r.context_menu(|ui| {
                    if ui.button("Chép FEN").clicked() {
                        ui.ctx().copy_text(fen.clone());
                        ui.close();
                    }
                });
                if scroll_to_current && cursor.is_none() {
                    r.scroll_to_me(None);
                }
                if reviewing {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Thế xuất phát:").small().weak());
                        score_cell(ui, None);
                    });
                }
                ui.add_space(2.0);

                for row in &rows {
                    let main = row.indent == 0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if !main {
                            // Vạch dọc cho từng cấp, để dễ thấy nước nào thuộc nhánh nào.
                            let gutter = egui::vec2(INDENT * row.indent as f32, ROW_H);
                            let (rect, _) = ui.allocate_exact_size(gutter, Sense::hover());
                            let half_gap = ui.spacing().item_spacing.y / 2.0;
                            for level in 0..row.indent {
                                let x = rect.left() + INDENT * level as f32 + 7.0;
                                ui.painter().vline(
                                    x,
                                    (rect.top() - half_gap)..=(rect.bottom() + half_gap),
                                    Stroke::new(1.0, weak.gamma_multiply(0.6)),
                                );
                            }
                            // Gạch ngang ở nước đầu của mỗi nhánh.
                            if row.variation_start {
                                let x = rect.right() - INDENT + 7.0;
                                ui.painter().hline(x..=(rect.right() + 1.0), rect.center().y, Stroke::new(1.5, weak));
                            }
                        }
                        for token in &row.tokens {
                            match *token {
                                Token::Toggle { at, instead, count, folded } => {
                                    let node = self.tree.node(instead);
                                    let arrow = if folded { "▶" } else { "▼" };
                                    let text = format!("{arrow} {count} nhánh thay {}{}", node.notation, node.suffix);
                                    // Nước đang xem nằm trong nhánh bị ẩn: tô màu để biết chỗ.
                                    let hides_cursor = folded
                                        && self.tree.children(at)[1..].iter().any(|&c| self.tree.contains(c, cursor));
                                    let color = if hides_cursor { LAST_MOVE } else { weak };
                                    let r = ui
                                        .add(egui::Button::new(egui::RichText::new(text).small().color(color)).small())
                                        .on_hover_text(if folded { "Hiện nhánh phụ" } else { "Ẩn nhánh phụ" });
                                    if r.clicked() {
                                        action = Some(Action::Fold(at));
                                    }
                                }
                                Token::Gap => {
                                    left_cell(ui, num_w + move_w + score_w + 8.0, ROW_H, |_| {});
                                }
                                Token::Move(id) => {
                                    let node = self.tree.node(id);
                                    let s = format!("{}{}", node.notation, node.suffix);
                                    let color = match node.side {
                                        _ if repeats.contains(&Some(id)) => purple,
                                        Side::Red => RED,
                                        Side::Black => strong,
                                    };
                                    let (cell, _) = ui.allocate_exact_size(egui::vec2(num_w, ROW_H), Sense::hover());
                                    let (label, size, tint) = match self.tree.option_of(id) {
                                        Some(k) => (format!("{}({k})", node.number), 11.0, ui.visuals().warn_fg_color),
                                        None => (node.number.to_string(), 13.0, weak),
                                    };
                                    ui.painter().text(cell.right_center(), Align2::RIGHT_CENTER, label, FontId::monospace(size), tint);
                                    let mut text = egui::RichText::new(s).monospace().color(color);
                                    text = if main { text.size(16.0) } else { text.size(15.0) };
                                    let button = egui::Button::selectable(cursor == Some(id), text);
                                    // Ô rộng cố định, ký hiệu canh trái.
                                    let r = left_cell(ui, move_w, ROW_H, |ui| ui.add(button));
                                    if r.clicked() {
                                        action = Some(Action::Goto(Some(id)));
                                    }
                                    let is_main_child = self.tree.is_main_child(id);
                                    r.context_menu(|ui| {
                                        if ui.button("Xem thế cờ sau nước này").clicked() {
                                            action = Some(Action::Goto(Some(id)));
                                            ui.close();
                                        }
                                        if ui.button("Chép FEN sau nước này").clicked() {
                                            ui.ctx().copy_text(node.fen.clone());
                                            ui.close();
                                        }
                                        if ui
                                            .add_enabled(!is_main_child || !main, egui::Button::new("Đưa nhánh này lên nhánh chính"))
                                            .clicked()
                                        {
                                            action = Some(Action::Promote(id));
                                            ui.close();
                                        }
                                        if ui.button("Xoá từ nước này trở đi").clicked() {
                                            action = Some(Action::Delete(id));
                                            ui.close();
                                        }
                                    });
                                    if scroll_to_current && cursor == Some(id) {
                                        r.scroll_to_me(None);
                                    }
                                    score_cell(ui, Some(id));
                                }
                            }
                        }
                    });
                }
            });

        match action {
            Some(Action::Goto(target)) => self.step_to(target),
            Some(Action::Promote(id)) => self.tree.promote(id),
            Some(Action::Delete(id)) => {
                let parent = self.tree.node(id).parent;
                let viewing_deleted = self.tree.contains(id, self.cursor);
                self.tree.delete(id);
                if viewing_deleted {
                    self.goto(parent);
                }
            }
            Some(Action::Fold(at)) => {
                if !self.folded.remove(&at) {
                    self.folded.insert(at);
                }
            }
            Some(Action::FoldAll(hide)) => {
                self.folded.clear();
                if hide {
                    self.folded.extend(branches);
                }
            }
            Some(Action::EngineHere) => self.engine_go_here = true,
            Some(Action::ReviewStart) => {
                let review = self.review.get_or_insert_with(|| Review::new(self.review_depth));
                review.start(&self.tree, self.review_depth);
            }
            Some(Action::ReviewStop) => {
                if let Some(r) = &mut self.review {
                    r.running = false;
                }
            }
            Some(Action::ReviewClear) => self.review = None,
            None => {}
        }
    }

    /// Cấp độ của máy: tick "Độ sâu" và/hoặc "Thời gian", nhập tham số bên cạnh.
    fn level_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Cấp độ");
            ui.menu_button("Mẫu ▾", |ui| {
                for (name, preset) in Level::PRESETS {
                    if ui.selectable_label(self.level == preset, name).clicked() {
                        self.level = preset;
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("Chọn nhanh một mức có sẵn");
        });
        let before = self.level;
        egui::Grid::new("level_grid").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.checkbox(&mut self.level.use_depth, "Độ sâu");
            ui.add_enabled(
                self.level.use_depth,
                egui::DragValue::new(&mut self.level.depth).range(1..=99).speed(0.2),
            );
            ui.label("");
            ui.end_row();

            ui.checkbox(&mut self.level.use_time, "Thời gian");
            ui.add_enabled(
                self.level.use_time,
                egui::DragValue::new(&mut self.level.seconds)
                    .range(0.1..=600.0)
                    .speed(0.1)
                    .fixed_decimals(1),
            );
            ui.label("giây/nước");
            ui.end_row();
        });
        // Luôn giữ ít nhất một giới hạn, không thì máy suy nghĩ mãi không đi.
        if !self.level.use_depth && !self.level.use_time {
            if before.use_depth {
                self.level.use_depth = true;
            } else {
                self.level.use_time = true;
            }
        }
        ui.label(egui::RichText::new(format!("Máy đi: {}", self.level.describe())).small().weak());
    }

    fn engine_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Engine").strong());
            if ui
                .button("⚙ Cài đặt")
                .on_hover_text(format!(
                    "Threads: {}, Hash: {} MB",
                    self.options.threads, self.options.hash_mb
                ))
                .clicked()
            {
                self.settings_draft = self.options;
                self.settings_msg = None;
                self.settings_open = true;
            }
        });
        let status_color = if self.engine.is_some() {
            HINT
        } else {
            ui.visuals().warn_fg_color
        };
        ui.label(egui::RichText::new(&self.engine_status).small().color(status_color));

        egui::CollapsingHeader::new("Đường dẫn engine")
            .default_open(self.engine.is_none())
            .show(ui, |ui| {
                let path = self.engine_path.trim().to_string();
                let label = if path.is_empty() {
                    "📂 Chọn file engine…".to_string()
                } else {
                    format!("📂 {path}")
                };
                let button = egui::Button::new(egui::RichText::new(label).small())
                    .wrap_mode(egui::TextWrapMode::Truncate)
                    .min_size(egui::vec2(ui.available_width(), 0.0));
                if ui
                    .add(button)
                    .on_hover_text(if path.is_empty() {
                        "Bấm để chọn file engine (ví dụ pikarust-engine/pikarust)".to_string()
                    } else {
                        format!("{path}\n\nBấm để chọn engine khác")
                    })
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.pick_engine(&ctx);
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!path.is_empty(), egui::Button::new("Kết nối lại")).clicked() {
                        let ctx = ui.ctx().clone();
                        self.connect_engine(&ctx);
                    }
                    if ui.add_enabled(self.engine.is_some(), egui::Button::new("Ngắt")).clicked() {
                        self.disconnect_engine();
                    }
                });
            });

        let connected = self.engine.is_some();
        ui.add_enabled_ui(connected, |ui| {
            ui.horizontal(|ui| {
                ui.label("Chế độ");
                for (side, label, color) in [
                    (Side::Red, "Máy Đỏ", RED_TEXT),
                    (Side::Black, "Máy Đen", ui.visuals().strong_text_color()),
                ] {
                    let mut on = self.engine_plays(side);
                    if ui.checkbox(&mut on, egui::RichText::new(label).color(color)).changed() {
                        self.set_engine_plays(side, on);
                    }
                }
            })
            .response
            .on_hover_text("Tick bên nào thì máy cầm bên đó. Không tick bên nào: hai người chơi; tick cả hai: máy đấu máy.");
            self.level_ui(ui);
            self.hints_ui(ui);
            ui.checkbox(&mut self.hide_engine_eval, "Ẩn đánh giá khi máy đi").on_hover_text(
                "Không hiện điểm, độ sâu và biến chính khi máy tính nước của nó (kể cả sau khi máy đã đi), \
                 để người chơi không biết máy định đi gì. Phân tích và gợi ý do bạn bấm vẫn hiện.",
            );
        });
        if !connected {
            self.stop_playing();
        }

        let thinking = self.search.as_ref().is_some_and(|s| !s.stop_sent);
        if self.book_waiting {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Máy đang tra thư viện cờ…");
            });
        } else if thinking {
            ui.horizontal(|ui| {
                ui.spinner();
                let what = match self.search.as_ref().map(|s| s.kind) {
                    Some(SearchKind::Play) => "Máy đang suy nghĩ…",
                    Some(SearchKind::Survey) => "Đang duyệt các nước…",
                    Some(SearchKind::Review) => "Đang chấm điểm ván…",
                    _ => "Đang phân tích…",
                };
                ui.label(what);
            });
        }

        self.eval_view(ui);
    }

    /// Dòng "Gợi ý": số phương án, ô tick để phân tích liên tục, rồi từng phương án. Mỗi phương án một
    /// màu, trùng màu mũi tên trên bàn cờ.
    fn hints_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let tick = ui.checkbox(&mut self.analyze, "Gợi ý").on_hover_text(
                "Phân tích liên tục thế đang xem và vẽ mũi tên các nước tốt nhất (phím H)",
            );
            if tick.changed() {
                self.hint = None;
            }
            if ui.add_enabled(self.hints > 0, egui::Button::new("−").small()).clicked() {
                self.hints -= 1;
            }
            ui.label(egui::RichText::new(self.hints.to_string()).strong()).on_hover_text("Số nước gợi ý");
            if ui.add_enabled(self.hints < analysis::MAX_LINES, egui::Button::new("+").small()).clicked() {
                self.hints += 1;
            }
            let note = match self.current_analysis() {
                Some(a) if a.depth > 0 => format!("độ sâu {}, {}k thế/s", a.depth, a.nps / 1000),
                _ if self.game.status != Status::Playing => "ván đã kết thúc".into(),
                _ if self.analyze => "đang chờ engine".into(),
                _ => String::new(),
            };
            ui.add(egui::Label::new(egui::RichText::new(note).small().weak()).truncate());
        });
        if !self.analyze {
            return;
        }
        const ROW_H: f32 = 36.0;
        let mut clicked = None;
        let mut play = None;
        let turn_color = if self.game.turn == Side::Red { RED_TEXT } else { ui.visuals().strong_text_color() };
        for i in 0..self.hints as usize {
            // Chưa có kết quả vẫn chừa chỗ, để các mục bên dưới không nhảy.
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_H), Sense::click());
            let painter = ui.painter_at(rect);
            let line = self.current_analysis().and_then(|a| a.lines.get(i));
            if let Some(line) = line {
                if resp.hovered() || self.hint == Some(line.mv) {
                    painter.rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
                }
                let text = |x: f32, y: f32, s: String, size: f32, color| {
                    painter.text(rect.left_top() + egui::vec2(x, y), Align2::LEFT_CENTER, s, FontId::monospace(size), color);
                };
                text(10.0, 11.0, format_score(Some(line.score), Side::Red), 13.0, ui.visuals().text_color());
                text(74.0, 11.0, line.words.first().cloned().unwrap_or_default(), 16.0, turn_color);
                text(10.0, 27.0, line.words[1.min(line.words.len())..].join(" "), 11.0, ui.visuals().weak_text_color());
                if resp.double_clicked() {
                    play = Some(line.mv);
                } else if resp.clicked() {
                    clicked = Some(line.mv);
                }
                let all = line.words.join(" ");
                resp.on_hover_text(format!("{all}\n\nBấm để chỉ xem mũi tên nước này, bấm đúp để đi."));
            }
            let bar = Rect::from_min_size(rect.min + egui::vec2(1.0, 4.0), egui::vec2(4.0, ROW_H - 8.0));
            painter.rect_filled(bar, 2.0, LINE_COLORS[i]);
        }
        if let Some(mv) = clicked {
            self.hint = if self.hint == Some(mv) { None } else { Some(mv) };
        }
        if let Some(mv) = play
            && !self.engine_to_move()
        {
            self.play_move(mv);
        }
    }

    /// Ô đánh giá: luôn hiện. Chưa phân tích thì là độ sâu 0, +0.00 (Cân), thanh nửa đỏ nửa đen.
    fn eval_view(&self, ui: &mut egui::Ui) {
        if self.hide_engine_eval && self.eval.as_ref().is_some_and(|e| e.from_play) {
            ui.label("Đánh giá: (đang ẩn)");
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 10.0), Sense::hover());
            ui.painter().rect_filled(rect, 3.0, Color32::from_gray(70));
            ui.label(egui::RichText::new("Biến chính: (đang ẩn)").small().weak());
            return;
        }
        let (depth, score, pv): (u32, Score, &[String]) = match &self.eval {
            Some(e) => (e.depth, e.score, &e.pv),
            None => (0, Score::Cp(0), &[]),
        };
        let (text, frac) = match score {
            Score::Cp(cp) => {
                let leader = if cp > 0 { "Đỏ ưu" } else if cp < 0 { "Đen ưu" } else { "Cân" };
                (
                    format!("{:+.2} ({leader})", cp as f32 / 100.0),
                    1.0 / (1.0 + (-(cp as f32) / 400.0).exp()),
                )
            }
            Score::Mate(n) => {
                let winner = if n > 0 { "Đỏ" } else { "Đen" };
                (format!("{winner} chiếu bí sau {} nước", n.abs()), if n > 0 { 1.0 } else { 0.0 })
            }
        };
        ui.label(format!("Đánh giá (độ sâu {depth}): {text}"));
        // Thanh ưu thế: phần đỏ là của bên Đỏ, phần đen là của bên Đen.
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 10.0), Sense::hover());
        let painter = ui.painter();
        let split = rect.left() + rect.width() * frac;
        painter.rect_filled(rect, 3.0, Color32::from_rgb(20, 20, 20));
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(split, rect.bottom())),
            3.0,
            RED,
        );
        painter.rect_stroke(rect, 3.0, Stroke::new(1.0, Color32::from_gray(110)), StrokeKind::Outside);
        if self.analyze && self.hints > 0 && self.current_analysis().is_some() {
            return; // các dòng gợi ý đã ghi biến chính
        }
        let pv: Vec<&str> = pv.iter().take(8).map(String::as_str).collect();
        ui.label(egui::RichText::new(format!("Biến chính: {}", pv.join(" "))).small());
    }

    // ---------------------------------------------------------------- Kỳ phổ

    /// Bàn cờ đi tới đâu thì kỳ phổ mở tới đó, nếu trong kỳ phổ có thế này. Trả về bàn cờ có đang
    /// ở đúng thế của kỳ phổ không.
    fn follow_kypho(&mut self) -> bool {
        let key = self.search_key();
        if let Some((followed, on_board)) = &self.kypho_followed
            && *followed == key
        {
            return *on_board;
        }
        let moves: Vec<Move> = self.game.history.iter().map(|r| r.mv).collect();
        let found = self.kypho.locate(&self.game.start_board, self.game.start_turn, &moves);
        if let Some(at) = found {
            self.kypho.cursor = at;
        }
        // Không đi qua đúng đường của kỳ phổ nhưng ra cùng thế cờ thì vẫn dùng được.
        let on_board = found.is_some() || self.kypho.fen_at(self.kypho.cursor) == self.game.fen();
        self.kypho_followed = Some((key, on_board));
        on_board
    }

    /// Chuyển kỳ phổ tới thế sau nước `at` và hiện thế đó trên bàn cờ. Nếu ván trên bàn đi qua
    /// thế xuất phát của kỳ phổ thì đường đi được thêm vào nhật ký (thành một nhánh), không làm mất
    /// các nước đã đi; không thì bàn cờ được thay bằng thế của kỳ phổ.
    fn kypho_show(&mut self, at: Option<KNodeId>) {
        // Đang xem kỳ phổ, máy khỏi chen vào.
        self.stop_playing();
        self.kypho.cursor = at;
        self.kypho_followed = None;
        let line = self.tree.path(self.tree.line_end(self.cursor));
        let mut moves: Vec<Move> = line.iter().map(|&id| self.tree.node(id).mv).collect();
        if let Some(offset) = self.kypho.offset_of(&self.game.start_board, self.game.start_turn, &moves) {
            moves.truncate(offset);
            moves.extend(self.kypho.path(at).iter().map(|&id| self.kypho.node(id).mv));
            let mut g = Game::from_position(self.game.start_board.clone(), self.game.start_turn);
            let mut cur = None;
            for mv in moves {
                if !g.replay(mv) {
                    break;
                }
                cur = self.tree.add_last(cur, &g);
            }
            self.step_to(cur);
        } else {
            self.load_game(self.kypho.game_at(at));
        }
    }

    /// Các nhánh của nhật ký: mỗi nhánh là đường đi từ nước đầu tới một nước cuối.
    fn log_lines(&self) -> Vec<Vec<NodeId>> {
        let mut out = Vec::new();
        let mut stack: Vec<Vec<NodeId>> = self.tree.children(None).iter().rev().map(|&c| vec![c]).collect();
        while let Some(path) = stack.pop() {
            let last = *path.last().expect("đường đi không rỗng");
            let children = self.tree.children(Some(last));
            if children.is_empty() {
                out.push(path);
            } else {
                for &c in children.iter().rev() {
                    let mut next = path.clone();
                    next.push(c);
                    stack.push(next);
                }
            }
        }
        out
    }

    /// Thêm phương án từ nhật ký: các nước của nhánh đang xem (từ đầu tới cuối nhánh), hoặc
    /// của mọi nhánh (`all`), được nhập vào kỳ phổ. Nước đã có thì giữ, nước mới thành
    /// phương án mới. Sau đó kỳ phổ chuyển tới đúng thế đang xem trên bàn cờ (nếu có).
    fn kypho_merge_from_log(&mut self, all: bool) {
        let lines = if all {
            self.log_lines()
        } else {
            vec![self.tree.path(self.tree.line_end(self.cursor))]
        };
        if lines.iter().all(|l| l.is_empty()) {
            self.kypho_status = Some("Nhật ký chưa có nước nào để thêm.".into());
            return;
        }
        let current = self.tree.path(self.cursor);
        let (start_board, start_turn) = (self.game.start_board.clone(), self.game.start_turn);
        let k = &mut self.kypho;
        self.kypho_followed = None;
        let (mut added, mut skipped) = (0, 0);
        let mut new_cursor = None;
        for line in &lines {
            let moves: Vec<Move> = line.iter().map(|&id| self.tree.node(id).mv).collect();
            match k.merge_line(&start_board, start_turn, &moves) {
                Some(m) => {
                    added += m.added;
                    // Thế đang xem nằm trên nhánh vừa nhập: kỳ phổ chuyển tới thế đó.
                    if line.starts_with(&current) && current.len() >= m.offset {
                        let j = current.len() - m.offset;
                        if j == 0 {
                            new_cursor = Some(None);
                        } else if let Some(&id) = m.nodes.get(j - 1) {
                            new_cursor = Some(Some(id));
                        }
                    }
                }
                None => skipped += 1,
            }
        }
        if let Some(c) = new_cursor {
            k.cursor = c;
        }
        let mut msg = if added == 0 {
            "Không có nước mới: các nước trong nhật ký đều đã có trong kỳ phổ.".to_string()
        } else {
            format!("Đã thêm {added} nước mới vào kỳ phổ.")
        };
        if skipped > 0 {
            msg.push_str(&format!(
                " {skipped} nhánh không đi qua thế xuất phát của kỳ phổ nên không thêm được."
            ));
        }
        self.kypho_status = Some(msg);
    }

    fn kypho_file_action(&mut self, action: KyphoFileAction) {
        if self.kypho.dirty && self.kypho_confirm != Some(action) {
            self.kypho_confirm = Some(action);
            return;
        }
        self.kypho_confirm = None;
        match action {
            KyphoFileAction::NewInitial => {
                self.kypho_ahead = None;
                self.kypho = Kypho::new(Board::initial(), Side::Red);
                self.kypho_path = None;
                self.kypho_status = None;
                self.kypho_show(None);
            }
            KyphoFileAction::NewCurrent => {
                self.kypho_ahead = None;
                self.kypho = Kypho::new(self.game.board.clone(), self.game.turn);
                self.kypho_path = None;
                self.kypho_status = None;
                self.kypho_show(None);
            }
            KyphoFileAction::Open => {
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Mở kỳ phổ")
                    .add_filter("Kỳ phổ", &[KYPHO_EXT]);
                if let Some(dir) = self.kypho_path.as_ref().and_then(|p| p.parent()) {
                    dialog = dialog.set_directory(dir);
                }
                let Some(path) = dialog.pick_file() else { return };
                let result = std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|t| Kypho::from_text(&t));
                match result {
                    Ok(k) => {
                        self.kypho_ahead = None;
                        self.kypho = k;
                        self.kypho_status = Some(format!("Đã mở {}", path.display()));
                        self.kypho_path = Some(path);
                        self.kypho_show(None);
                    }
                    Err(e) => self.kypho_status = Some(format!("Không mở được: {e}")),
                }
            }
        }
    }

    fn kypho_save(&mut self, save_as: bool) {
        let k = &self.kypho;
        let path = match (&self.kypho_path, save_as) {
            (Some(p), false) => p.clone(),
            _ => {
                let clean: String = k
                    .name
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
                    .collect();
                let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
                let name = if clean.is_empty() { "ky-pho".to_string() } else { clean };
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Lưu kỳ phổ")
                    .add_filter("Kỳ phổ", &[KYPHO_EXT])
                    .set_file_name(format!("{name}.{KYPHO_EXT}"));
                if let Some(dir) = self.kypho_path.as_ref().and_then(|p| p.parent()) {
                    dialog = dialog.set_directory(dir);
                }
                let Some(mut p) = dialog.save_file() else { return };
                if p.extension().is_none() {
                    p.set_extension(KYPHO_EXT);
                }
                p
            }
        };
        match std::fs::write(&path, k.to_text()) {
            Ok(()) => {
                self.kypho.dirty = false;
                self.kypho_status = Some(format!("Đã lưu {}", path.display()));
                self.kypho_path = Some(path);
            }
            Err(e) => self.kypho_status = Some(format!("Không lưu được: {e}")),
        }
    }

    fn kypho_ui(&mut self, ui: &mut egui::Ui) {
        #[derive(Clone, Copy)]
        enum Act {
            Show(Option<KNodeId>),
            Delete(KNodeId),
            Shift(KNodeId, bool),
            File(KyphoFileAction),
            Save(bool),
            Merge(bool),
        }
        let mut act = None;

        let on_board = self.follow_kypho();
        // Tạo - Mở - Lưu - Thêm.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.menu_button("Tạo ▾", |ui| {
                if ui.button("Từ thế ban đầu").clicked() {
                    act = Some(Act::File(KyphoFileAction::NewInitial));
                    ui.close();
                }
                if ui.button("Từ thế đang xem trên bàn cờ").clicked() {
                    act = Some(Act::File(KyphoFileAction::NewCurrent));
                    ui.close();
                }
            });
            if ui.button("Mở…").clicked() {
                act = Some(Act::File(KyphoFileAction::Open));
            }
            let dirty = self.kypho.dirty;
            let label = if dirty { egui::RichText::new("● Lưu").color(ui.visuals().warn_fg_color) } else { "Lưu".into() };
            if ui.button(label).on_hover_text(if dirty { "Có thay đổi chưa lưu" } else { "Lưu ra file .kypho" }).clicked() {
                act = Some(Act::Save(false));
            }
            if ui.button("Lưu thành…").clicked() {
                act = Some(Act::Save(true));
            }
            ui.menu_button("Thêm ▾", |ui| {
                if ui.button("Nhánh đang xem trong nhật ký").clicked() {
                    act = Some(Act::Merge(false));
                    ui.close();
                }
                if ui.button("Tất cả các nhánh trong nhật ký").clicked() {
                    act = Some(Act::Merge(true));
                    ui.close();
                }
            })
            .response
            .on_hover_text(
                "Đánh trên bàn cờ rồi bấm đây để thêm các nước đó vào kỳ phổ. \
                 Nước đã có thì giữ nguyên, nước mới thành phương án mới.",
            );
        });
        if let Some(pending) = self.kypho_confirm {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Kỳ phổ chưa lưu.").color(ui.visuals().warn_fg_color));
                if ui.button("Bỏ thay đổi").clicked() {
                    act = Some(Act::File(pending));
                }
                if ui.button("Huỷ").clicked() {
                    self.kypho_confirm = None;
                }
            });
        }
        if let Some(status) = &self.kypho_status {
            ui.add(egui::Label::new(egui::RichText::new(status).small().weak()).truncate());
        }

        let mut expanded = self.kypho_expanded;
        let k = &mut self.kypho;

        // Tên và ghi chú chung.
        ui.horizontal(|ui| {
            let button = if k.notes.trim().is_empty() { "Ghi chú" } else { "Ghi chú ●" };
            let w = ui.available_width() - 80.0;
            if ui.add(egui::TextEdit::singleline(&mut k.name).hint_text("Tên kỳ phổ").desired_width(w)).changed() {
                k.dirty = true;
            }
            ui.toggle_value(&mut self.kypho_notes_open, button).on_hover_text("Ghi chú chung của kỳ phổ");
        });
        if self.kypho_notes_open {
            egui::ScrollArea::vertical().id_salt("kypho_notes").max_height(90.0).show(ui, |ui| {
                let edit = egui::TextEdit::multiline(&mut k.notes)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text("Ghi chú chung của kỳ phổ");
                if ui.add(edit).changed() {
                    k.dirty = true;
                }
            });
        }

        // Đường đi, gọn trong một dòng: về đầu, hai nước cuối, rồi nút lùi / tiến.
        let cursor = k.cursor;
        let path = k.path(cursor);
        let mut ahead = k.path(self.kypho_ahead);
        if !ahead.starts_with(&path) {
            self.kypho_ahead = cursor;
            ahead = path.clone();
        }
        // Tiến: theo đường vừa lùi nếu còn, không thì theo phương án đầu tiên.
        let next = ahead.get(path.len()).copied().filter(|id| k.children(cursor).contains(id));
        let next = next.or_else(|| k.children(cursor).first().copied());
        let prev = path.last().map(|&id| k.node(id).parent);
        let side_of = |i: usize| if i % 2 == 0 { k.start_turn } else { k.start_turn.opponent() };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui.selectable_label(cursor.is_none(), "Đầu").on_hover_text("Về thế xuất phát của kỳ phổ").clicked() {
                act = Some(Act::Show(None));
            }
            let first = path.len().saturating_sub(2);
            if first > 0 {
                ui.label(egui::RichText::new("…").weak());
            }
            for (i, &id) in path.iter().enumerate().skip(first) {
                ui.label(egui::RichText::new((i + 1).to_string()).monospace().weak());
                let color = if side_of(i) == Side::Red { RED_TEXT } else { ui.visuals().strong_text_color() };
                let text = egui::RichText::new(&k.node(id).notation).monospace().color(color);
                let mut r = ui.selectable_label(cursor == Some(id), text);
                if !k.node(id).title.trim().is_empty() {
                    r = r.on_hover_text(k.node(id).title.trim());
                }
                if r.clicked() {
                    act = Some(Act::Show(Some(id)));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(next.is_some(), egui::Button::new("▶")).on_hover_text("Nước sau trong kỳ phổ").clicked() {
                    act = Some(Act::Show(next));
                }
                if ui.add_enabled(prev.is_some(), egui::Button::new("◀")).on_hover_text("Nước trước trong kỳ phổ").clicked() {
                    act = prev.map(Act::Show);
                }
            });
        });

        if !on_board {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Thế trên bàn chưa có ở đây.").small().color(ui.visuals().warn_fg_color));
                if ui.small_button("Về thế của kỳ phổ").clicked() {
                    act = Some(Act::Show(cursor));
                }
            });
        }

        // Danh sách nước đi tiếp.
        let children: Vec<KNodeId> = k.children(cursor).to_vec();
        let red_to_move = side_of(path.len()) == Side::Red;
        let move_color = if red_to_move { RED_TEXT } else { ui.visuals().strong_text_color() };
        // Nước đi to hơn chữ thường 30% để dễ nghiên cứu.
        let move_size = egui::TextStyle::Monospace.resolve(ui.style()).size * 1.3;
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("kypho_moves")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if children.is_empty() {
                    ui.label(egui::RichText::new("Chưa có phương án nào. Đi quân trên bàn cờ rồi bấm Thêm.").small().weak());
                }
                for (i, &id) in children.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("{}.", i + 1)).weak());
                        let notation = k.node(id).notation.clone();
                        let r = ui
                            .add(
                                egui::Button::selectable(false, egui::RichText::new(notation).monospace().size(move_size).color(move_color))
                                    .min_size(egui::vec2(76.0, 0.0)),
                            )
                            .on_hover_text("Đi nước này: bàn cờ hiện thế sau nước đó, danh sách chuyển sang các nước tiếp theo");
                        if r.clicked() {
                            act = Some(Act::Show(Some(id)));
                        }
                        ui.checkbox(&mut k.node_mut(id).arrow, "").on_hover_text("Tick để vẽ mũi tên nước này trên bàn cờ");
                        let more = k.children(Some(id)).len();
                        if more > 0 {
                            ui.label(egui::RichText::new(format!("›{more}")).small().weak())
                                .on_hover_text(format!("Có {more} phương án đi tiếp"));
                        }
                        // Nút sắp xếp / xoá nằm bên phải, tiêu đề chiếm phần còn lại.
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.menu_button("⋯", |ui| {
                                for (label, a) in [
                                    ("⬆ Chuyển lên", Act::Shift(id, true)),
                                    ("⬇ Chuyển xuống", Act::Shift(id, false)),
                                    ("✕ Xoá (cùng các nước sau nó)", Act::Delete(id)),
                                ] {
                                    if ui.button(label).clicked() {
                                        act = Some(a);
                                        ui.close();
                                    }
                                }
                            });
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                let n = k.node(id);
                                let has_note = !n.note.trim().is_empty();
                                let open = expanded == Some(id);
                                let arrow = if open { "▾ " } else { "▸ " };
                                let text = if n.title.trim().is_empty() {
                                    let hint = if has_note { "(chưa có tiêu đề)" } else { "tiêu đề, ghi chú…" };
                                    egui::RichText::new(format!("{arrow}{hint}")).italics().weak()
                                } else {
                                    egui::RichText::new(format!("{arrow}{}", n.title.trim()))
                                };
                                let mut r = ui.add(
                                    egui::Button::new(text)
                                        .frame(false)
                                        .wrap_mode(egui::TextWrapMode::Truncate),
                                );
                                if has_note && !open {
                                    // Rê chuột để đọc nhanh vài dòng đầu của ghi chú.
                                    let preview: String = n.note.lines().take(6).collect::<Vec<_>>().join("\n");
                                    r = r.on_hover_text(preview);
                                }
                                if r.clicked() {
                                    expanded = if open { None } else { Some(id) };
                                }
                            });
                        });
                    });
                    // Khung tiêu đề + ghi chú của phương án đang mở.
                    if expanded == Some(id) {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let node = k.node_mut(id);
                            let mut changed = false;
                            ui.label(egui::RichText::new("Tiêu đề").small().weak());
                            changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut node.title)
                                        .hint_text("Ví dụ: Bình phong mã")
                                        .desired_width(f32::INFINITY),
                                )
                                .changed();
                            ui.label(egui::RichText::new("Ghi chú").small().weak());
                            changed |= ui
                                .add(
                                    egui::TextEdit::multiline(&mut node.note)
                                        .hint_text("Nhận xét, diễn biến, ý đồ của nước đi…")
                                        .desired_rows(6)
                                        .desired_width(f32::INFINITY),
                                )
                                .changed();
                            if changed {
                                k.dirty = true;
                            }
                            if ui.small_button("▴ Thu gọn").clicked() {
                                expanded = None;
                            }
                        });
                    }
                }
            });

        self.kypho_expanded = expanded;
        match act {
            Some(Act::Show(at)) => self.kypho_show(at),
            Some(Act::Delete(id)) => {
                self.kypho.delete(id);
                self.kypho_followed = None;
            }
            Some(Act::Shift(id, up)) => {
                self.kypho.shift(id, up);
            }
            Some(Act::File(a)) => self.kypho_file_action(a),
            Some(Act::Save(as_new)) => self.kypho_save(as_new),
            Some(Act::Merge(all)) => self.kypho_merge_from_log(all),
            None => {}
        }
    }

    /// Cửa sổ biên bản ván đấu.
    fn info_window(&mut self, ctx: &egui::Context) {
        let mut open = self.info_open;
        // Kết quả của nhánh đang xem (đi tới cuối nhánh chính), nếu ván đã kết thúc.
        let mut line_end = Game::from_position(self.game.start_board.clone(), self.game.start_turn);
        for id in self.tree.path(self.tree.line_end(self.cursor)) {
            line_end.replay(self.tree.node(id).mv);
        }
        let game_result = match line_end.status {
            Status::Won(Side::Red) => Some(Outcome::RedWins),
            Status::Won(Side::Black) => Some(Outcome::BlackWins),
            Status::Draw => Some(Outcome::Draw),
            _ => None,
        };
        let mut close = false;
        egui::Window::new("📝 Biên bản ván đấu")
            .open(&mut open)
            .default_width(420.0)
            .resizable(true)
            .show(ctx, |ui| {
                let info = &mut self.info;
                let wide = ui.available_width() - 90.0;
                egui::Grid::new("info_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label("Ngày giờ");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut info.date).hint_text("dd/mm/yyyy").desired_width(100.0));
                        ui.add(egui::TextEdit::singleline(&mut info.time).hint_text("hh:mm").desired_width(56.0));
                        if ui.button("🕒 Bây giờ").on_hover_text("Điền ngày giờ hiện tại").clicked() {
                            info.fill_now();
                        }
                    });
                    ui.end_row();
                    for (label, field, hint) in [
                        ("Giải đấu", &mut info.event, "Tên giải"),
                        ("Vòng", &mut info.round, "Ví dụ: 3, bán kết"),
                        ("Địa điểm", &mut info.site, ""),
                        ("Bên Đỏ", &mut info.red, "Tên đấu thủ cầm quân Đỏ"),
                        ("Bên Đen", &mut info.black, "Tên đấu thủ cầm quân Đen"),
                    ] {
                        ui.label(label);
                        ui.add(egui::TextEdit::singleline(field).hint_text(hint).desired_width(wide));
                        ui.end_row();
                    }
                    ui.label("Kết quả");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("info_result")
                            .selected_text(info.result.name())
                            .show_ui(ui, |ui| {
                                for o in Outcome::ALL {
                                    ui.selectable_value(&mut info.result, o, o.name());
                                }
                            });
                        if let Some(r) = game_result
                            && info.result != r
                            && ui.button(format!("Theo ván: {}", r.name())).clicked()
                        {
                            info.result = r;
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label("Ghi chú");
                ui.add(
                    egui::TextEdit::multiline(&mut info.notes)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY)
                        .hint_text("Nhận xét, diễn biến, nước hay / nước hỏng…"),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Biên bản được lưu cùng file ván cờ khi bấm Lưu… (Ctrl+S).")
                        .small()
                        .weak(),
                );
                ui.horizontal(|ui| {
                    if ui.button("Xoá biên bản").clicked() {
                        *info = GameInfo::default();
                    }
                    if ui.button("Đóng").clicked() {
                        close = true;
                    }
                });
            });
        self.info_open = open && !close;
    }

    /// Bắt đầu (hoặc làm lại) việc duyệt các nước của thế cờ hiện tại.
    fn start_survey(&mut self) {
        // Lượt Survey đang chạy (nếu có) thuộc lần duyệt cũ: dừng để khỏi ghi nhầm.
        if let (Some(engine), Some(s)) = (self.engine.as_mut(), self.search.as_mut())
            && s.kind == SearchKind::Survey
            && !s.stop_sent
        {
            engine.stop();
            s.stop_sent = true;
        }
        let key = self.search_key();
        self.survey = Some(Survey::new(&self.game, key, self.survey_shallow, self.survey_deep));
    }

    fn survey_ui(&mut self, ui: &mut egui::Ui) {
        let key = self.search_key();
        let has_current = self.survey.as_ref().is_some_and(|sv| sv.key == key);
        let blocked = if self.engine.is_none() {
            Some("Chưa kết nối engine.")
        } else if self.setup.is_some() {
            Some("Đang xếp cờ.")
        } else if self.game.status != Status::Playing {
            Some("Ván cờ đã kết thúc.")
        } else if self.engine_to_move() {
            Some("Đang tới lượt máy đi.")
        } else {
            None
        };

        ui.horizontal(|ui| {
            ui.label("Độ sâu");
            ui.add(egui::DragValue::new(&mut self.survey_shallow).range(1..=40)).on_hover_text("Lượt 1: chấm nhanh mọi nước");
            ui.label("rồi");
            ui.add(egui::DragValue::new(&mut self.survey_deep).range(1..=80)).on_hover_text("Lượt 2: chấm lại sâu hơn, từ nước tốt nhất");
        });
        if self.survey_deep < self.survey_shallow {
            self.survey_deep = self.survey_shallow;
        }

        let running = has_current && self.survey.as_ref().is_some_and(|sv| sv.running);
        let mut start = false;
        ui.horizontal(|ui| {
            match has_current {
                true if running => {
                    if ui.button("⏸ Dừng").clicked()
                        && let Some(sv) = &mut self.survey
                    {
                        sv.running = false;
                    }
                }
                true => {
                    if ui.add_enabled(blocked.is_none(), egui::Button::new("▶ Tiếp tục")).clicked()
                        && let Some(sv) = &mut self.survey
                    {
                        sv.running = true;
                    }
                    if ui.add_enabled(blocked.is_none(), egui::Button::new("↻ Duyệt lại")).clicked() {
                        start = true;
                    }
                }
                false => {
                    if ui.add_enabled(blocked.is_none(), egui::Button::new("▶ Bắt đầu duyệt")).clicked() {
                        start = true;
                    }
                }
            }
        });
        if start {
            self.start_survey();
        }
        if let Some(reason) = blocked {
            ui.label(egui::RichText::new(reason).small().color(ui.visuals().warn_fg_color));
        }

        let Some(sv) = self.survey.as_ref().filter(|sv| sv.key == key) else {
            if self.survey.is_some() {
                ui.label("Thế cờ đã thay đổi. Bấm \"Bắt đầu duyệt\" để duyệt thế cờ hiện tại.");
            } else {
                ui.label(format!(
                    "{} có {} nước hợp lệ. Lượt 1 chấm từng nước ở độ sâu {}, lượt 2 ở độ sâu {}, \
                     lượt 3 phân tích tiếp nước tốt nhất.",
                    self.game.turn.name(),
                    self.game.all_legal_moves().len(),
                    self.survey_shallow,
                    self.survey_deep,
                ));
            }
            return;
        };

        // Tiến độ.
        let turn = sv.turn;
        let paused = if sv.running { "" } else { " (đã dừng)" };
        match sv.phase {
            Phase::Shallow | Phase::Deep => {
                let (done, total) = sv.progress();
                let (n, d) = if sv.phase == Phase::Shallow {
                    (1, sv.shallow_depth)
                } else {
                    (2, sv.deep_depth)
                };
                ui.label(format!("Lượt {n} (độ sâu {d}): {done}/{total} nước{paused}"));
                ui.add(
                    egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                        .desired_height(8.0)
                        .fill(HINT),
                );
            }
            Phase::Best => {
                ui.label(format!("Lượt 3: phân tích sâu nước tốt nhất{paused}"));
                if let (Some(i), Some(line)) = (sv.best, &sv.best_line) {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}  ·  độ sâu {}  ·  {}",
                            sv.entries[i].notation,
                            line.depth,
                            format_score(Some(line.score), turn)
                        ))
                        .strong()
                        .color(HINT),
                    );
                    if line.pv.len() > 1 {
                        let pv: Vec<&str> = line.pv.iter().take(10).map(String::as_str).collect();
                        ui.label(egui::RichText::new(format!("Biến chính: {}", pv.join(" "))).small());
                    }
                }
            }
        }
        ui.label(egui::RichText::new("Điểm theo bên Đỏ. Bấm để xem mũi tên, bấm đúp để đi.").small().weak())
            .on_hover_text("+ là Đỏ ưu, - là Đen ưu; M+3: Đỏ chiếu bí sau 3 nước");

        // Bảng nước đi.
        let searching = self
            .search
            .as_ref()
            .filter(|s| s.kind == SearchKind::Survey && !s.stop_sent)
            .and_then(|s| s.target.clone());
        let rows: Vec<(Move, String, String, String, bool, bool)> = sv
            .display_order()
            .into_iter()
            .map(|i| {
                let e = &sv.entries[i];
                let busy = searching.as_deref() == Some(e.uci.as_str());
                let cell = |score: Option<Score>, this_phase: bool| {
                    if score.is_some() {
                        format_score(score, turn)
                    } else if busy && this_phase {
                        "…".to_string()
                    } else {
                        "–".to_string()
                    }
                };
                (
                    e.mv,
                    e.notation.clone(),
                    cell(e.shallow, sv.phase == Phase::Shallow),
                    cell(e.deep, sv.phase == Phase::Deep),
                    busy,
                    sv.best == Some(i),
                )
            })
            .collect();
        let (d1, d2) = (sv.shallow_depth, sv.deep_depth);
        let mut clicked = None;
        let mut play = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("survey_table")
                .num_columns(4)
                .striped(true)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("#").strong());
                    ui.label(egui::RichText::new("Nước").strong());
                    ui.label(egui::RichText::new(format!("Độ sâu {d1}")).strong());
                    ui.label(egui::RichText::new(format!("Độ sâu {d2}")).strong());
                    ui.end_row();
                    for (k, (mv, notation, s1, s2, busy, best)) in rows.iter().enumerate() {
                        ui.label(format!("{}", k + 1));
                        let mut text = egui::RichText::new(notation.as_str()).monospace();
                        if *best {
                            text = text.strong().color(HINT);
                        } else if *busy {
                            text = text.color(LAST_MOVE);
                        }
                        let r = ui.selectable_label(self.hint == Some(*mv), text);
                        if r.double_clicked() {
                            play = Some(*mv);
                        } else if r.clicked() {
                            clicked = Some(*mv);
                        }
                        ui.label(egui::RichText::new(s1.as_str()).monospace());
                        ui.label(egui::RichText::new(s2.as_str()).monospace());
                        ui.end_row();
                    }
                });
        });
        if let Some(mv) = clicked {
            self.hint = if self.hint == Some(mv) { None } else { Some(mv) };
        }
        if let Some(mv) = play
            && !self.engine_to_move()
        {
            self.play_move(mv);
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.settings_open;
        let mut close = false;
        egui::Window::new("Cài đặt engine")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(330.0);
                let cpus = engine::cpu_threads();
                let draft = &mut self.settings_draft;
                egui::Grid::new("engine_settings")
                    .num_columns(2)
                    .spacing([12.0, 10.0])
                    .show(ui, |ui| {
                        ui.label("Threads (luồng):");
                        ui.add(egui::Slider::new(&mut draft.threads, 1..=cpus.max(1)));
                        ui.end_row();

                        ui.label("Hash (bảng băm):");
                        egui::ComboBox::from_id_salt("hash_mb")
                            .selected_text(format_mb(draft.hash_mb))
                            .show_ui(ui, |ui| {
                                for mb in Options::HASH_CHOICES {
                                    ui.selectable_value(&mut draft.hash_mb, mb, format_mb(mb));
                                }
                            });
                        ui.end_row();
                    });
                ui.label(
                    egui::RichText::new(format!(
                        "Máy có {cpus} luồng CPU. Nhiều luồng hơn thì máy nghĩ nhanh hơn nhưng tốn CPU hơn. Hash lớn giúp phân tích lâu tốt hơn, nhưng đừng đặt quá RAM còn trống."
                    ))
                    .small()
                    .weak(),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(egui::RichText::new("Áp dụng").strong()).clicked() {
                        self.options = self.settings_draft;
                        if self.engine.is_some() {
                            self.pending_options = Some(self.options);
                        }
                        self.settings_msg = Some(format!(
                            "Đã áp dụng: {} luồng, {}",
                            self.options.threads,
                            format_mb(self.options.hash_mb)
                        ));
                    }
                    if ui.button("Mặc định").clicked() {
                        self.settings_draft = Options::default();
                    }
                    if ui.button("Đóng").clicked() {
                        close = true;
                    }
                });
                if let Some(msg) = &self.settings_msg {
                    ui.label(egui::RichText::new(msg).small().color(HINT));
                }
            });
        self.settings_open = open && !close;
    }

    /// Các mũi tên cần vẽ trên bàn cờ: (nước, màu, bề rộng theo ô), cái sau đè lên cái trước.
    fn arrows(&mut self) -> Vec<(Move, Color32, f32)> {
        if self.setup.is_some() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.game.status == Status::Playing {
            if let Some(mv) = self.hint {
                out.push((mv, HINT_ARROW, 0.13));
            } else {
                let lines: Vec<Move> = self
                    .current_analysis()
                    .map(|a| a.lines.iter().take(self.hints as usize).map(|l| l.mv).collect())
                    .unwrap_or_default();
                if let Some(mv) = self.book_arrow() {
                    // Trùng với gợi ý của engine thì vẽ to hơn để còn thấy viền.
                    out.push((mv, BOOK_ARROW, if lines.contains(&mv) { 0.27 } else { 0.15 }));
                }
                for (i, &mv) in lines.iter().enumerate().rev() {
                    out.push((mv, LINE_COLORS[i], if i == 0 { 0.15 } else { 0.09 }));
                }
            }
        }
        if self.tool == Tool::Kypho && !self.ziga.playing() && self.follow_kypho() {
            let color = if self.game.turn == Side::Red { RED_ARROW } else { BLACK_ARROW };
            for &id in self.kypho.children(self.kypho.cursor) {
                let node = self.kypho.node(id);
                if node.arrow {
                    out.push((node.mv, color, 0.13));
                }
            }
        }
        for (_, color, _) in &mut out {
            *color = color.gamma_multiply(0.8);
        }
        out
    }

    fn board_view(&mut self, ui: &mut egui::Ui) {
        let arrows = self.arrows();
        let avail = ui.available_rect_before_wrap();
        // Bàn cờ 9x10 giao điểm, chừa lề hơn nửa ô mỗi bên.
        const PAD: f32 = 0.3;
        let cell = (avail.width() / (COLS as f32 + PAD)).min(avail.height() / (ROWS as f32 + PAD));
        let size = Vec2::new(cell * (COLS as f32 + PAD), cell * (ROWS as f32 + PAD));
        let rect = Rect::from_center_size(avail.center(), size);
        let resp = ui.allocate_rect(rect, Sense::click());
        let painter = ui.painter_at(rect);

        let origin = rect.min + Vec2::splat(cell * (0.5 + PAD / 2.0));
        let flipped = self.flipped;
        let editing = self.setup.is_some();
        let board = match &self.setup {
            Some(s) => s.board.clone(),
            None => self.game.board.clone(),
        };
        let to_screen = move |(c, r): Pos| -> Pos2 {
            let (c, r) = if flipped { (COLS - 1 - c, ROWS - 1 - r) } else { (c, r) };
            origin + Vec2::new(c as f32 * cell, r as f32 * cell)
        };
        let from_screen = move |p: Pos2| -> Option<Pos> {
            let v = (p - origin) / cell;
            let (c, r) = (v.x.round() as i32, v.y.round() as i32);
            let near = (v.x - c as f32).abs() < 0.45 && (v.y - r as f32).abs() < 0.45;
            if !near || !(0..COLS).contains(&c) || !(0..ROWS).contains(&r) {
                return None;
            }
            Some(if flipped { (COLS - 1 - c, ROWS - 1 - r) } else { (c, r) })
        };

        // Nền gỗ và khung.
        painter.rect_filled(rect, 6.0, BOARD_BG);
        let frame = Rect::from_two_pos(to_screen((0, 0)), to_screen((COLS - 1, ROWS - 1)));
        painter.rect_stroke(
            frame.expand(cell * 0.08),
            0.0,
            Stroke::new(2.5, LINE),
            StrokeKind::Middle,
        );

        let thin = Stroke::new(1.2, LINE);
        // Đường ngang.
        for r in 0..ROWS {
            painter.line_segment([to_screen((0, r)), to_screen((COLS - 1, r))], thin);
        }
        // Đường dọc: hai cột biên kéo suốt, các cột giữa bị sông cắt.
        for c in 0..COLS {
            if c == 0 || c == COLS - 1 {
                painter.line_segment([to_screen((c, 0)), to_screen((c, ROWS - 1))], thin);
            } else {
                painter.line_segment([to_screen((c, 0)), to_screen((c, 4))], thin);
                painter.line_segment([to_screen((c, 5)), to_screen((c, 9))], thin);
            }
        }
        // Đường chéo cung tướng.
        for (top, bottom) in [(0, 2), (7, 9)] {
            painter.line_segment([to_screen((3, top)), to_screen((5, bottom))], thin);
            painter.line_segment([to_screen((5, top)), to_screen((3, bottom))], thin);
        }
        // Dấu vị trí pháo và tốt.
        let marks: [Pos; 14] = [
            (1, 2), (7, 2), (1, 7), (7, 7),
            (0, 3), (2, 3), (4, 3), (6, 3), (8, 3),
            (0, 6), (2, 6), (4, 6), (6, 6), (8, 6),
        ];
        for pos in marks {
            draw_position_mark(&painter, to_screen(pos), cell, pos.0, thin);
        }
        // Sông.
        let river_y = (to_screen((0, 4)).y + to_screen((0, 5)).y) / 2.0;
        let river_font = FontId::new(cell * 0.42, FontFamily::Proportional);
        let (left_txt, right_txt) = if self.has_cjk {
            ("楚 河", "漢 界")
        } else {
            ("SỞ HÀ", "HÁN GIỚI")
        };
        let (left_txt, right_txt) = if flipped { (right_txt, left_txt) } else { (left_txt, right_txt) };
        painter.text(
            Pos2::new(frame.left() + frame.width() * 0.25, river_y),
            Align2::CENTER_CENTER,
            left_txt,
            river_font.clone(),
            LINE,
        );
        painter.text(
            Pos2::new(frame.left() + frame.width() * 0.75, river_y),
            Align2::CENTER_CENTER,
            right_txt,
            river_font,
            LINE,
        );
        // Chấm đỏ ở góc phải, phía quân Đỏ: dưới khi bàn cờ bình thường, trên khi đã xoay.
        let inset = cell * 0.2;
        let dot = if flipped {
            Pos2::new(rect.right() - inset, rect.top() + inset)
        } else {
            Pos2::new(rect.right() - inset, rect.bottom() - inset)
        };
        painter.circle(dot, cell * 0.1, side_color(Side::Red), Stroke::new(1.5, PIECE_FACE));

        // Nước đi cuối.
        if !editing && let Some(last) = self.game.last_move() {
            for pos in [last.from, last.to] {
                let p = to_screen(pos);
                painter.rect_stroke(
                    Rect::from_center_size(p, Vec2::splat(cell * 0.92)),
                    4.0,
                    Stroke::new(2.0, LAST_MOVE),
                    StrokeKind::Middle,
                );
            }
        }

        // Tướng đang bị chiếu.
        if !editing && self.game.status == Status::Playing && self.game.in_check()
            && let Some(g) = self.game.board.find_general(self.game.turn) {
                painter.circle_filled(
                    to_screen(g),
                    cell * 0.52,
                    Color32::from_rgba_unmultiplied(255, 0, 0, 110),
                );
            }

        // Quân cờ.
        let radius = cell * 0.42;
        for (pos, piece) in board.pieces() {
            let center = to_screen(pos);
            draw_piece(&painter, center, radius, piece, self.use_hanzi);
            if !editing && Some(pos) == self.selected {
                painter.circle_stroke(center, radius + 3.0, Stroke::new(3.0, HINT));
            }
        }

        // Gợi ý nước đi.
        for &t in &self.targets {
            let p = to_screen(t);
            if board.get(t).is_some() {
                painter.circle_stroke(p, radius + 2.0, Stroke::new(3.0, HINT));
            } else {
                painter.circle_filled(p, cell * 0.12, HINT);
            }
        }

        // Mũi tên: thư viện cờ nằm dưới, rồi tới gợi ý của engine (nước tốt nhất to và nằm trên), kỳ phổ.
        for (mv, color, width) in arrows {
            draw_arrow(&painter, to_screen(mv.from), to_screen(mv.to), cell * width, color);
        }

        // Thông báo kết thúc ván.
        if !editing && let Status::Won(side) = self.game.status {
            let banner = Rect::from_center_size(rect.center(), Vec2::new(cell * 6.0, cell * 1.4));
            painter.rect_filled(banner, 10.0, Color32::from_black_alpha(190));
            painter.text(
                banner.center(),
                Align2::CENTER_CENTER,
                format!("Chiếu bí! {} thắng", side.name()),
                FontId::proportional(cell * 0.5),
                Color32::WHITE,
            );
        }

        if let Some(setup) = self.setup.as_mut() {
            let pos = resp.interact_pointer_pos().and_then(from_screen);
            if let Some(pos) = pos {
                if resp.clicked() {
                    setup.place(pos);
                } else if resp.secondary_clicked() {
                    setup.board.set(pos, None);
                    setup.changed();
                }
            }
        } else if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos().and_then(from_screen) {
                self.on_click(pos);
            } else {
                self.clear_selection();
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return; // đang gõ chữ (ví dụ ô FEN)
        }
        let (save, open) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(egui::Key::S),
                i.modifiers.command && i.key_pressed(egui::Key::O),
            )
        });
        if save && self.setup.is_none() {
            self.save_game();
        }
        if open {
            self.open_game();
        }
        if self.setup.is_some() {
            if ctx.input(|i| !i.modifiers.any() && i.key_pressed(egui::Key::F)) {
                self.flipped = !self.flipped;
            }
            return; // các phím khác chỉ dùng khi đang chơi
        }
        let (undo, new, flip, hint) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(egui::Key::Z),
                !i.modifiers.any() && i.key_pressed(egui::Key::N),
                !i.modifiers.any() && i.key_pressed(egui::Key::F),
                !i.modifiers.any() && i.key_pressed(egui::Key::H),
            )
        });
        if hint && self.engine.is_some() {
            self.analyze = !self.analyze;
            self.hint = None;
        }
        if undo {
            self.undo();
        }
        let (left, right, home, end) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Home),
                i.key_pressed(egui::Key::End),
            )
        });
        if left && let Some(id) = self.cursor {
            self.step_to(self.tree.node(id).parent);
        }
        if right && let Some(&next) = self.tree.children(self.cursor).first() {
            self.step_to(Some(next));
        }
        if home && self.cursor.is_some() {
            self.step_to(None);
        }
        let end_node = self.tree.line_end(self.cursor);
        if end && end_node != self.cursor {
            self.step_to(end_node);
        }
        if new {
            self.new_game();
        }
        if flip {
            self.flipped = !self.flipped;
        }
    }
}

fn side_color(side: Side) -> Color32 {
    match side {
        Side::Red => RED,
        Side::Black => BLACK,
    }
}

fn draw_arrow(painter: &egui::Painter, a: Pos2, b: Pos2, width: f32, color: Color32) {
    let dir = (b - a).normalized();
    let side = Vec2::new(-dir.y, dir.x) * width;
    let base = b - dir * width * 2.4;
    painter.add(egui::Shape::convex_polygon(
        vec![a + side / 2.0, base + side / 2.0, base - side / 2.0, a - side / 2.0],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(vec![base + side * 1.4, b, base - side * 1.4], color, Stroke::NONE));
}

fn draw_piece(painter: &egui::Painter, center: Pos2, radius: f32, piece: Piece, use_hanzi: bool) {
    let color = side_color(piece.side);
    painter.circle_filled(center + Vec2::new(1.5, 2.0), radius, Color32::from_black_alpha(60));
    painter.circle(center, radius, PIECE_FACE, Stroke::new(2.0, color));
    painter.circle_stroke(center, radius * 0.82, Stroke::new(1.0, color));
    let (label, size) = if use_hanzi {
        (piece.hanzi(), radius * 1.1)
    } else if piece.letter().len() > 1 {
        (piece.letter(), radius * 0.8)
    } else {
        (piece.letter(), radius * 1.0)
    };
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        FontId::new(size, FontFamily::Proportional),
        color,
    );
}

/// Nút chọn quân trong bảng xếp cờ.
fn piece_button(ui: &mut egui::Ui, piece: Piece, selected: bool, use_hanzi: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 6.0, HINT.gamma_multiply(0.6));
    } else if resp.hovered() {
        painter.rect_filled(rect, 6.0, ui.visuals().widgets.hovered.bg_fill);
    }
    draw_piece(painter, rect.center(), 12.5, piece, use_hanzi);
    resp
}

/// Vẽ dấu góc nhỏ quanh giao điểm (vị trí ban đầu của pháo và tốt).
fn draw_position_mark(painter: &egui::Painter, p: Pos2, cell: f32, col: i32, stroke: Stroke) {
    let gap = cell * 0.08;
    let len = cell * 0.18;
    for sx in [-1.0f32, 1.0] {
        // Không vẽ phía ngoài mép bàn cờ.
        if (col == 0 && sx < 0.0) || (col == COLS - 1 && sx > 0.0) {
            continue;
        }
        for sy in [-1.0f32, 1.0] {
            let corner = p + Vec2::new(sx * gap, sy * gap);
            painter.line_segment([corner, corner + Vec2::new(sx * len, 0.0)], stroke);
            painter.line_segment([corner, corner + Vec2::new(0.0, sy * len)], stroke);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if std::mem::take(&mut self.fit_window) {
            let (inner, monitor) = ui.ctx().input(|i| (i.viewport().inner_rect, i.viewport().monitor_size));
            let narrow = inner.is_none_or(|r| r.width() < WIDE_SIZE.x - 50.0);
            if narrow {
                // Không vượt quá màn hình (chừa chỗ cho thanh tác vụ, viền cửa sổ).
                let size = monitor.map_or(WIDE_SIZE, |m| WIDE_SIZE.min(m - Vec2::new(40.0, 80.0)));
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            }
        }
        self.handle_shortcuts(ui.ctx());
        self.poll_ziga();
        self.drive_engine();
        // Đang chơi trên Ziga thì nhường tiếng cho trang web.
        let on_ziga = self.ziga.is_open();
        self.sounds.update_music(on_ziga);
        egui::Panel::right("side_panel")
            .resizable(true)
            .default_size(260.0)
            .min_size(220.0)
            .show(ui, |ui| self.side_panel(ui));
        // Khung nhật ký riêng, nằm bên trái khung chức năng (ẩn khi đang xếp cờ).
        if self.setup.is_none() {
            egui::Panel::right("log_panel")
                .resizable(true)
                .default_size(360.0)
                .min_size(350.0)
                .show(ui, |ui| {
                    // Nửa trên là nhật ký, nửa dưới là ba tab.
                    // Mỗi nửa có khung cố định và bị cắt ở mép, nên nội dung dài tới đâu cũng không đè lên nửa kia.
                    let rect = ui.available_rect_before_wrap();
                    let (top, bottom) = rect.split_top_bottom_at_fraction(0.5);
                    let half = |ui: &mut egui::Ui, id: &str, rect: Rect| {
                        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
                        child.shrink_clip_rect(rect.expand2(egui::vec2(6.0, 0.0)));
                        child
                    };
                    let mut log = half(ui, "log_half", top.with_max_y(top.max.y - 4.0));
                    log.add_space(8.0);
                    self.move_log(&mut log);
                    ui.painter().hline(rect.x_range(), bottom.min.y, ui.visuals().widgets.noninteractive.bg_stroke);
                    let mut tools = half(ui, "tool_half", bottom.with_min_y(bottom.min.y + 2.0));
                    self.tool_panel(&mut tools);
                    ui.allocate_rect(rect, Sense::hover());
                });
        }
        let fill = ui.visuals().panel_fill;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(fill).inner_margin(12.0))
            .show(ui, |ui| self.board_view(ui));
        if self.settings_open {
            let ctx = ui.ctx().clone();
            self.settings_window(&ctx);
        }
        if self.info_open {
            let ctx = ui.ctx().clone();
            self.info_window(&ctx);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(OPTIONS_KEY, self.options.to_config());
        storage.set_string(SOUND_KEY, self.sounds.volume.to_config());
        let book = [(self.book_enabled, "on"), (self.book_red, "red"), (self.book_black, "black"), (self.book_hint, "hint")]
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, s)| *s)
            .collect::<Vec<_>>()
            .join(" ");
        storage.set_string(BOOK_KEY, book);
        storage.set_string(HIDE_EVAL_KEY, if self.hide_engine_eval { "1" } else { "0" }.to_string());
        storage.set_string(HINTS_KEY, format!("{}{}", self.hints, if self.analyze { " on" } else { "" }));
        storage.set_string(TOOL_KEY, self.tool.config().to_string());
        storage.set_string(LEVEL_KEY, self.level.to_config());
        storage.set_string(ZIGA_DIR_KEY, self.ziga.dir.display().to_string());
        storage.set_string(ZIGA_WATCHED_KEY, if self.ziga.save_watched { "1" } else { "0" }.to_string());
        storage.set_string(LAYOUT_KEY, "1".to_string());
    }
}

/// Một ô rộng cố định `w`, nội dung canh trái và canh giữa theo chiều dọc.
fn left_cell<R>(ui: &mut egui::Ui, w: f32, h: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        egui::vec2(w, h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(egui::vec2(w, h));
            add(ui)
        },
    )
    .inner
}

/// Điểm của thư viện cờ (theo bên đi `mover`) hiển thị theo bên Đỏ. Điểm rất lớn
/// là thắng/thua chắc (thư viện dùng khoảng ±30000 cho thế đã tính ra kết quả).
fn book_score(score: Option<i32>, mover: Side) -> String {
    let Some(v) = score else { return String::new() };
    let red = if mover == Side::Red { v } else { -v };
    match red {
        r if r >= 20000 => "Đỏ thắng".to_string(),
        r if r <= -20000 => "Đen thắng".to_string(),
        r => format!("{:+.2}", r as f32 / 100.0),
    }
}

/// Điểm của một nước (theo góc nhìn bên `mover`) hiển thị theo góc nhìn bên Đỏ.
fn format_score(score: Option<Score>, mover: Side) -> String {
    let Some(score) = score else { return "–".to_string() };
    let red = if mover == Side::Red { score } else { score.negate() };
    match red {
        Score::Cp(v) => format!("{:+.2}", v as f32 / 100.0),
        Score::Mate(n) if n > 0 => format!("M+{n}"),
        Score::Mate(n) => format!("M-{}", n.abs()),
    }
}

fn format_mb(mb: u32) -> String {
    if mb >= 1024 && mb % 1024 == 0 {
        format!("{} GB", mb / 1024)
    } else {
        format!("{mb} MB")
    }
}

#[cfg(test)]
mod level_tests {
    use super::*;

    #[test]
    fn limits_and_config() {
        let mut l = Level { use_depth: true, depth: 12, use_time: false, seconds: 2.5 };
        assert_eq!(l.limit(), Limit::Depth(12));
        l.use_time = true;
        assert_eq!(l.limit(), Limit::DepthTime(12, 2500));
        assert_eq!(l.describe(), "độ sâu 12 hoặc 2.5 giây, tuỳ cái nào đến trước");
        l.use_depth = false;
        assert_eq!(l.limit(), Limit::MoveTime(2500));
        assert_eq!(Level::from_config(&l.to_config()), l);
        // Cấu hình hỏng: không tick ô nào, số vô lý.
        let bad = Level::from_config("use_depth=0 use_time=0 depth=0 seconds=-5");
        assert!(bad.use_depth && bad.depth == 1 && bad.seconds == 0.1);
        assert_eq!(Level::from_config(""), Level::default());
    }
}
