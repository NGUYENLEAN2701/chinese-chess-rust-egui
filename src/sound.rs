//! Hiệu ứng âm thanh và nhạc nền, dùng chung file với app Kotlin (tạo bằng `tools/make_sounds.py` bên đó).

use eframe::egui;
use rodio::buffer::SamplesBuffer;
use rodio::cpal::{self, ErrorKind};
use rodio::mixer::Mixer;
use rodio::source::Source;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Mức to nhất của nhạc nền, để nhạc không át tiếng quân.
const MUSIC_MAX: f32 = 0.93;
static MUSIC: &[u8] = include_bytes!("../assets/sound/music.ogg");

/// Độ dài thật của bản nhạc, tính theo mẫu mỗi kênh (76,8 giây). Bộ giải mã trả thêm 22 ms đệm ở cuối
/// file, để nguyên mà lặp thì nghe khựng một nhịp.
const MUSIC_FRAMES: usize = 3_386_880;

/// Nhạc nền lặp mãi, chỗ nối liền mạch.
struct Song {
    pass: Decoder<Cursor<&'static [u8]>>,
    left: usize,
}

impl Song {
    fn new() -> Option<Song> {
        let pass = Decoder::new_vorbis(Cursor::new(MUSIC)).ok()?;
        let left = MUSIC_FRAMES * usize::from(pass.channels().get());
        Some(Song { pass, left })
    }
}

impl Iterator for Song {
    type Item = rodio::Sample;

    fn next(&mut self) -> Option<rodio::Sample> {
        if self.left == 0 {
            *self = Song::new()?;
        }
        self.left -= 1;
        self.pass.next()
    }
}

impl Source for Song {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.pass.channels()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.pass.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    /// Cạch: gỗ chạm gỗ.
    Move,
    /// Rắc: gỗ gãy.
    Capture,
    /// Ting.
    Check,
    /// Tèng teng.
    Mate,
    /// Tùng tùng: trống.
    Draw,
}

impl Sfx {
    fn data(self) -> &'static [u8] {
        match self {
            Sfx::Move => include_bytes!("../assets/sound/move.ogg"),
            Sfx::Capture => include_bytes!("../assets/sound/capture.ogg"),
            Sfx::Check => include_bytes!("../assets/sound/check.ogg"),
            Sfx::Mate => include_bytes!("../assets/sound/mate.ogg"),
            Sfx::Draw => include_bytes!("../assets/sound/draw.ogg"),
        }
    }
}

fn add_effect(mixer: &Mixer, sfx: Sfx, gain: f32, delay_ms: u64) {
    if let Ok(sound) = Decoder::new_vorbis(Cursor::new(sfx.data())) {
        // Giải mã hết rồi mới đưa vào bộ trộn: gói đầu của file Vorbis rỗng, đưa thẳng bộ giải mã vào
        // thì rodio tưởng tiếng đã hết và không phát gì.
        let sound = SamplesBuffer::new(sound.channels(), sound.sample_rate(), sound.collect::<Vec<_>>());
        mixer.add(sound.amplify(gain).delay(Duration::from_millis(delay_ms)));
    }
}

/// Âm lượng tính theo phần trăm, 0 là tắt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    pub effects: u8,
    pub music: u8,
}

impl Default for Volume {
    fn default() -> Self {
        Volume { effects: 100, music: 50 }
    }
}

impl Volume {
    pub fn to_config(self) -> String {
        format!("effects={} music={}", self.effects, self.music)
    }

    pub fn from_config(s: &str) -> Volume {
        let mut v = Volume::default();
        for part in s.split_whitespace() {
            match part.split_once('=') {
                Some(("effects", x)) => v.effects = x.parse().unwrap_or(v.effects).min(100),
                Some(("music", x)) => v.music = x.parse().unwrap_or(v.music).min(100),
                _ => {}
            }
        }
        v
    }
}

/// Tai nghe theo thang luỹ thừa, nên bình phương để kéo nửa thanh thì nghe nhỏ đi rõ rệt.
fn loudness(level: u8) -> f32 {
    (f32::from(level) / 100.0).powi(2)
}

#[derive(Default)]
pub struct Sounds {
    pub volume: Volume,
    // `music` đứng trước để được huỷ trước loa.
    music: Option<Player>,
    /// Chỉ mở loa khi cần phát tiếng đầu tiên.
    speaker: Option<MixerDeviceSink>,
    /// Không mở được loa: thôi thử lại tới khi người dùng chỉnh âm lượng.
    pub error: Option<String>,
    /// Loa đang mở bị hỏng giữa chừng (rút thiết bị, dịch vụ âm thanh khởi động lại): phải mở lại.
    broken: Arc<AtomicBool>,
    reopen_at: Option<Instant>,
    ctx: egui::Context,
}

fn open_speaker(broken: Arc<AtomicBool>, ctx: egui::Context) -> Result<MixerDeviceSink, rodio::DeviceSinkError> {
    let on_error = move |e: cpal::Error| {
        // Tiếng khựng thoáng qua hay loa tự chuyển thì vẫn phát tiếp được.
        if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied) {
            // Loa hỏng thì lỗi báo dồn dập: chỉ đánh thức giao diện một lần để bỏ nó đi.
            if !broken.swap(true, Ordering::Relaxed) {
                ctx.request_repaint();
            }
        }
    };
    let mut speaker = DeviceSinkBuilder::from_default_device()?.with_error_callback(on_error).open_sink_or_fallback()?;
    speaker.log_on_drop(false);
    Ok(speaker)
}

impl Sounds {
    pub fn new(volume: Volume, ctx: egui::Context) -> Sounds {
        Sounds { volume, ctx, ..Default::default() }
    }

    fn speaker(&mut self) -> Option<&MixerDeviceSink> {
        if self.broken.load(Ordering::Relaxed) {
            self.music = None;
            self.speaker = None;
            self.broken = Arc::default();
            self.reopen_at = Some(Instant::now() + Duration::from_secs(2));
        }
        if let Some(t) = self.reopen_at {
            // Hẹn vẽ lại đúng lúc mở loa (khung hình nào cũng phải hẹn lại, egui không nhớ).
            self.ctx.request_repaint_after(t.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
        if self.speaker.is_none() && self.error.is_none() && self.reopen_at.is_none_or(|t| Instant::now() >= t) {
            self.reopen_at = None;
            match open_speaker(self.broken.clone(), self.ctx.clone()) {
                Ok(s) => self.speaker = Some(s),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        self.speaker.as_ref()
    }

    /// Phát hiệu ứng sau `delay_ms`; các tiếng có thể chồng lên nhau.
    pub fn play(&mut self, sfx: Sfx, delay_ms: u64) {
        let gain = loudness(self.volume.effects);
        if gain == 0.0 {
            return;
        }
        if let Some(speaker) = self.speaker() {
            add_effect(speaker.mixer(), sfx, gain, delay_ms);
        }
    }

    /// Gọi mỗi khung hình: phát, dừng, chỉnh nhạc nền theo âm lượng. `quiet`: tạm dừng nhạc.
    pub fn update_music(&mut self, quiet: bool) {
        if self.broken.load(Ordering::Relaxed) {
            self.speaker(); // bỏ loa hỏng, kể cả khi nhạc đang tắt
        }
        let gain = MUSIC_MAX * loudness(self.volume.music);
        if gain == 0.0 || quiet {
            if let Some(m) = &self.music {
                m.pause();
            }
            return;
        }
        if self.music.is_none() {
            let Some(speaker) = self.speaker() else { return };
            let Some(song) = Song::new() else { return };
            let player = Player::connect_new(speaker.mixer());
            player.set_volume(gain);
            player.append(song);
            self.music = Some(player);
        }
        if let Some(m) = &self.music {
            if m.volume() != gain {
                m.set_volume(gain);
            }
            if m.is_paused() {
                m.play();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_decodes() {
        for sfx in [Sfx::Move, Sfx::Capture, Sfx::Check, Sfx::Mate, Sfx::Draw] {
            let peak = Decoder::new_vorbis(Cursor::new(sfx.data())).unwrap().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(peak > 0.3, "{sfx:?} quá nhỏ: {peak}");
        }
    }

    #[test]
    fn music_loops() {
        let once = MUSIC_FRAMES * 2;
        let samples: Vec<f32> = Song::new().unwrap().take(once + 10_000).collect();
        assert_eq!(samples.len(), once + 10_000);
        assert!(samples[once..] == samples[..10_000], "lượt sau phải giống lượt đầu");
        // Chỗ nối không có khoảng lặng hay bước nhảy.
        let step = |i: usize| (samples[i] - samples[i - 2]).abs();
        assert!((once - 200..once + 200).all(|i| step(i) < 0.05));
        assert!(samples[once - 400..once].iter().any(|x| x.abs() > 0.01));
    }

    #[test]
    fn effects_play_while_the_music_is_paused() {
        let song = Song::new().unwrap();
        let (mixer, mut out) = rodio::mixer::mixer(song.channels(), rodio::SampleRate::new(48_000).unwrap());
        let mut peak = |ms: usize| (0..ms * 96).fold(0.0f32, |a, _| a.max(out.next().unwrap_or(0.0).abs()));
        let music = Player::connect_new(&mixer);
        music.append(song);
        assert!(peak(1000) > 0.05);
        music.pause();
        peak(100);
        assert_eq!(peak(500), 0.0);
        add_effect(&mixer, Sfx::Move, 1.0, 0);
        add_effect(&mixer, Sfx::Mate, 1.0, 1000);
        assert!(peak(300) > 0.3, "tiếng quân");
        assert_eq!(peak(600), 0.0);
        assert!(peak(500) > 0.3, "tèng teng");
    }

    #[test]
    fn volume_config() {
        let v = Volume { effects: 0, music: 35 };
        assert_eq!(Volume::from_config(&v.to_config()), v);
        assert_eq!(Volume::from_config("effects=250 music=x"), Volume { effects: 100, music: 50 });
        assert_eq!(loudness(50), 0.25);
    }
}
