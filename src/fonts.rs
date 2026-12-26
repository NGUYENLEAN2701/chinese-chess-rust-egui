//! Nạp font chữ Hán từ hệ thống (font mặc định của egui không có chữ Hán).

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

/// Các đường dẫn font CJK hay gặp trên Linux, Windows và macOS.
const CANDIDATES: &[&str] = &[
    // Debian / Ubuntu / Mint (gói fonts-noto-cjk)
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
    // Arch / Manjaro (noto-fonts-cjk)
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    // Fedora
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
    // WenQuanYi
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
    "/usr/share/fonts/TTF/wqy-microhei.ttc",
    // AR PL
    "/usr/share/fonts/truetype/arphic/uming.ttc",
    // Windows
    "C:\\Windows\\Fonts\\msyh.ttc",
    "C:\\Windows\\Fonts\\simsun.ttc",
    // macOS
    "/System/Library/Fonts/PingFang.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
];

/// Thêm font CJK làm font dự phòng. Có thể chỉ định font riêng bằng biến môi
/// trường `XIANGQI_FONT=/đường/dẫn/font.ttf`. Trả về `true` nếu nạp được.
pub fn install_cjk_font(ctx: &egui::Context) -> bool {
    let env_path = std::env::var("XIANGQI_FONT").ok();
    let paths = env_path.iter().map(String::as_str).chain(CANDIDATES.iter().copied());

    for path in paths {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut fonts = FontDefinitions::default();
        fonts
            .font_data
            .insert("cjk".to_owned(), Arc::new(FontData::from_owned(bytes)));
        // Đặt ở cuối: chữ Latin/tiếng Việt vẫn dùng font mặc định,
        // chỉ chữ Hán mới rơi xuống font này.
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push("cjk".to_owned());
        }
        ctx.set_fonts(fonts);
        return true;
    }
    false
}
