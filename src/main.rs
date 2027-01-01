mod analysis;
mod app;
mod cloudbook;
mod engine;
mod fonts;
mod game;
mod kypho;
mod record;
mod review;
mod rules;
mod sound;
mod survey;
mod tree;
mod ziga;

fn main() -> eframe::Result {
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Cờ tướng - Rust + egui")
        // Trùng tên file .desktop / StartupWMClass để thanh tác vụ nhận đúng biểu tượng.
        .with_app_id("co-tuong")
        .with_inner_size([1300.0, 800.0])
        .with_min_inner_size([900.0, 560.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icon/chinese_chess.png")) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "co_tuong",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
