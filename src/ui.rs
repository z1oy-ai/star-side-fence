//! Окно настроек: разметка и фигуры. Текст рисуется поверх средствами Windows.
use crate::config::{Config, ANIMS, THEMES};
use crate::draw::{circle, fill, rrect, solid};
use tiny_skia::*;

pub const W: f32 = 460.0;
pub const H: f32 = 440.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Click { Theme(usize), Anim(usize), Speed(usize), Spin, Zoom }

pub struct Item {
    pub click: Click,
    pub rect: (f32, f32, f32, f32),
    pub label: &'static str,
    pub on: bool,
}

pub struct Label {
    pub text: &'static str,
    pub x: f32,
    pub y: f32,
    pub bold: bool,
}

pub fn labels() -> [Label; 4] {
    [
        Label { text: "Оформление", x: 24.0, y: 16.0, bold: true },
        Label { text: "Тема", x: 24.0, y: 68.0, bold: false },
        Label { text: "Анимация открытия", x: 24.0, y: 148.0, bold: false },
        Label { text: "Скорость анимации", x: 24.0, y: 228.0, bold: false },
    ]
}

pub fn items(c: &Config) -> Vec<Item> {
    let mut v = Vec::new();
    let mut row = |y: f32, names: &[&'static str], selected: usize, make: fn(usize) -> Click| {
        let gap = 8.0;
        let w = (W - 48.0 - gap * (names.len() - 1) as f32) / names.len() as f32;
        for (i, &label) in names.iter().enumerate() {
            let x = 24.0 + i as f32 * (w + gap);
            v.push(Item { click: make(i), rect: (x, y, w, 38.0), label, on: i == selected });
        }
    };
    let t = THEMES.iter().position(|x| *x == c.theme).unwrap_or(2);
    let a = ANIMS.iter().position(|x| *x == c.anim).unwrap_or(0);
    row(94.0, &["Тёмная", "Светлая", "Как в системе"], t, Click::Theme);
    row(174.0, &["Плавная", "Пружина", "Каскад", "Нет"], a, Click::Anim);
    row(254.0, &["Медленно", "Обычно", "Быстро"], c.speed, Click::Speed);
    v.push(Item { click: Click::Spin, rect: (24.0, 320.0, W - 48.0, 40.0), label: "Звезда крутится при открытии", on: c.spin });
    v.push(Item { click: Click::Zoom, rect: (24.0, 368.0, W - 48.0, 40.0), label: "Значки увеличиваются при наведении", on: c.zoom });
    v
}

pub fn apply(c: &mut Config, click: Click) {
    match click {
        Click::Theme(i) => c.theme = THEMES[i],
        Click::Anim(i) => c.anim = ANIMS[i],
        Click::Speed(i) => c.speed = i,
        Click::Spin => c.spin = !c.spin,
        Click::Zoom => c.zoom = !c.zoom,
    }
}

pub fn is_toggle(c: Click) -> bool {
    matches!(c, Click::Spin | Click::Zoom)
}

pub fn render(s: f32, dark: bool, c: &Config, hover: Option<Click>) -> Pixmap {
    let mut pm = Pixmap::new((W * s).round() as u32, (H * s).round() as u32).unwrap();
    let ts = Transform::from_scale(s, s);
    let (bg, card, over, line) = if dark {
        ([28, 27, 33], [44, 42, 52], [58, 55, 68], [66, 63, 78])
    } else {
        ([244, 243, 249], [255, 255, 255], [234, 232, 246], [218, 215, 232])
    };
    let rgb = |c: [u8; 3]| solid(c[0], c[1], c[2], 255);
    pm.fill(Color::from_rgba8(bg[0], bg[1], bg[2], 255));
    let accent = solid(104, 100, 224, 255);
    // разделитель и подчёркивание активной вкладки
    fill(&mut pm, &rrect(0.0, 48.0, W, 1.0, 0.0), &rgb(line), ts);
    fill(&mut pm, &rrect(24.0, 45.0, 96.0, 3.0, 1.5), &accent, ts);

    for it in items(c) {
        let (x, y, w, h) = it.rect;
        let hot = hover == Some(it.click);
        let shape = rrect(x, y, w, h, 10.0);
        if is_toggle(it.click) {
            fill(&mut pm, &shape, &rgb(if hot { over } else { card }), ts);
            let (sx, sy) = (x + w - 52.0, y + 10.0);
            let track = rrect(sx, sy, 40.0, 20.0, 10.0);
            fill(&mut pm, &track, &if it.on { accent.clone() } else { rgb(line) }, ts);
            let knob = circle(sx + if it.on { 30.0 } else { 10.0 }, sy + 10.0, 7.0);
            fill(&mut pm, &knob, &solid(255, 255, 255, 255), ts);
        } else {
            let paint = if it.on { accent.clone() } else { rgb(if hot { over } else { card }) };
            fill(&mut pm, &shape, &paint, ts);
        }
    }
    pm
}
