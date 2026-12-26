//! Окно настроек целиком: разметка, фигуры и текст.
use crate::config::{Config, Slider, ANIMS, THEMES};
use crate::items::{Item, Kind, MAX_CUSTOM};
use crate::draw::{circle, fill, rrect, solid, stroke};
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use tiny_skia::*;

/// Базовый размер окна в логических пикселях.
pub const W: f32 = 720.0;
pub const H: f32 = 586.0;
pub const TITLE_H: f32 = 44.0;
const SIDE: f32 = 176.0;

pub struct Fonts {
    pub regular: FontVec,
    pub bold: FontVec,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Close,
    Minimize,
    Maximize,
    Theme(usize),
    Anim(usize),
    Spin,
    Slider(Slider),
    Reset,
    Tab(usize),
    Mode(usize),
    AddFolder,
    AddFile,
    ChangeIcon(usize),
    Remove(usize),
}

type R = (f32, f32, f32, f32);

fn content_x(w: f32) -> (f32, f32) {
    let width = (w - SIDE - 48.0).min(620.0);
    (SIDE + (w - SIDE - width) / 2.0, width)
}

/// Дорожка ползунка (логические координаты).
fn track(w: f32, s: Slider) -> (f32, f32, f32) {
    let (x, cw) = content_x(w);
    let y = match s {
        Slider::Speed => 230.0,
        Slider::Size => 312.0,
        Slider::Spacing => 354.0,
        Slider::Opacity => 396.0,
        Slider::Zoom => 438.0,
    };
    (x + 190.0, y, cw - 190.0 - 88.0)
}

/// Значение ползунка для курсора в точке `px`.
pub fn value_at(w: f32, s: Slider, px: f32) -> f32 {
    let (x, _, len) = track(w, s);
    let (min, max, _) = s.range();
    s.snap(min + ((px - x) / len).clamp(0.0, 1.0) * (max - min))
}

fn segments(w: f32, y: f32, n: usize) -> impl Iterator<Item = R> {
    let (x, cw) = content_x(w);
    let each = (cw - 24.0) / n as f32;
    (0..n).map(move |i| (x + 12.0 + i as f32 * each, y, each, 30.0))
}

fn row_y(i: usize) -> f32 {
    176.0 + i as f32 * 40.0
}

/// Все активные области окна шириной `w` на вкладке `tab`.
fn areas(w: f32, tab: usize, n: usize) -> Vec<(Hit, R)> {
    let mut v = vec![
        (Hit::Close, (12.0, 12.0, 20.0, 20.0)),
        (Hit::Minimize, (32.0, 12.0, 20.0, 20.0)),
        (Hit::Maximize, (52.0, 12.0, 20.0, 20.0)),
        (Hit::Tab(0), (14.0, 56.0, SIDE - 28.0, 32.0)),
        (Hit::Tab(1), (14.0, 94.0, SIDE - 28.0, 32.0)),
        (Hit::Reset, (14.0, H - 52.0, SIDE - 28.0, 32.0)),
    ];
    let (x, cw) = content_x(w);
    if tab == 1 {
        v.extend(segments(w, 86.0, 2).enumerate().map(|(i, r)| (Hit::Mode(i), r)));
        for i in 0..n {
            v.push((Hit::ChangeIcon(i), (x + cw - 120.0, row_y(i) + 5.0, 72.0, 28.0)));
            v.push((Hit::Remove(i), (x + cw - 42.0, row_y(i) + 5.0, 30.0, 28.0)));
        }
        if n < MAX_CUSTOM {
            let half = (cw - 10.0) / 2.0;
            v.push((Hit::AddFolder, (x, 514.0, half, 36.0)));
            v.push((Hit::AddFile, (x + half + 10.0, 514.0, half, 36.0)));
        }
        return v;
    }
    v.extend(segments(w, 86.0, 3).enumerate().map(|(i, r)| (Hit::Theme(i), r)));
    v.extend(segments(w, 168.0, 4).enumerate().map(|(i, r)| (Hit::Anim(i), r)));
    for s in crate::config::SLIDERS {
        let (x, y, len) = track(w, s);
        v.push((Hit::Slider(s), (x - 10.0, y - 14.0, len + 20.0, 28.0)));
    }
    v.push((Hit::Spin, (x, 488.0, cw, 46.0)));
    v
}

pub fn hit(w: f32, tab: usize, n: usize, px: f32, py: f32) -> Option<Hit> {
    areas(w, tab, n)
        .into_iter()
        .find(|(_, (x, y, rw, rh))| px >= *x && px < x + rw && py >= *y && py < y + rh)
        .map(|a| a.0)
}

/// Нажатие на выбор или переключатель (ползунки и кнопки окна — отдельно).
pub fn apply(c: &mut Config, hit: Hit) {
    match hit {
        Hit::Theme(i) => c.theme = THEMES[i],
        Hit::Anim(i) => c.anim = ANIMS[i],
        Hit::Spin => c.spin = !c.spin,
        Hit::Mode(i) => c.in_app = i == 1,
        Hit::Reset => *c = Config::default(),
        _ => {}
    }
}

#[derive(Clone, Copy)]
pub enum Align { Left, Center, Right }

pub struct Canvas<'a> {
    pub pm: Pixmap,
    pub s: f32,
    pub fonts: &'a Fonts,
}

impl Canvas<'_> {
    pub fn rect(&mut self, r: R, radius: f32, c: [u8; 3]) {
        let ts = Transform::from_scale(self.s, self.s);
        fill(&mut self.pm, &rrect(r.0, r.1, r.2, r.3, radius), &solid(c[0], c[1], c[2], 255), ts);
    }

    pub fn dot(&mut self, x: f32, y: f32, r: f32, c: [u8; 4]) {
        let ts = Transform::from_scale(self.s, self.s);
        fill(&mut self.pm, &circle(x, y, r), &solid(c[0], c[1], c[2], c[3]), ts);
    }

    /// Обрезает строку с «…», чтобы она уместилась в `max` пикселей макета.
    pub fn fit(&self, t: &str, size: f32, bold: bool, max: f32) -> String {
        let font = if bold { &self.fonts.bold } else { &self.fonts.regular };
        let em = font.units_per_em().unwrap_or(2048.0);
        let sf = font.as_scaled(PxScale::from(size * font.height_unscaled() / em));
        let width = |s: &str| s.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum::<f32>();
        if width(t) <= max {
            return t.to_string();
        }
        let mut out: String = t.to_string();
        while !out.is_empty() && width(&out) + width("…") > max {
            out.pop();
        }
        out + "…"
    }

    /// Текст, отцентрованный по вертикали вокруг `cy`.
    pub fn text(&mut self, t: &str, x: f32, cy: f32, size: f32, bold: bool, c: [u8; 3], align: Align) {
        let font = if bold { &self.fonts.bold } else { &self.fonts.regular };
        let em = font.units_per_em().unwrap_or(2048.0);
        let scale = PxScale::from(size * self.s * font.height_unscaled() / em);
        let sf = font.as_scaled(scale);
        let width: f32 = t.chars().map(|ch| sf.h_advance(font.glyph_id(ch))).sum();
        let mut pen = x * self.s
            - match align {
                Align::Left => 0.0,
                Align::Center => width / 2.0,
                Align::Right => width,
            };
        let base = (cy * self.s + size * self.s * 0.36).round();
        let (pw, ph) = (self.pm.width() as i32, self.pm.height() as i32);
        let data = self.pm.data_mut();
        for ch in t.chars() {
            let id = font.glyph_id(ch);
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, base));
            pen += sf.h_advance(id);
            let Some(outline) = font.outline_glyph(glyph) else { continue };
            let b = outline.px_bounds();
            outline.draw(|gx, gy, cov| {
                let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px < 0 || py < 0 || px >= pw || py >= ph {
                    return;
                }
                let a = cov.clamp(0.0, 1.0);
                let i = ((py * pw + px) * 4) as usize;
                for k in 0..3 {
                    data[i + k] = (c[k] as f32 * a + data[i + k] as f32 * (1.0 - a)) as u8;
                }
            });
        }
    }
}

/// `w`, `h` — размер окна в логических пикселях, `s` — масштаб.
pub struct Palette {
    pub bg: [u8; 3],
    pub side: [u8; 3],
    pub card: [u8; 3],
    pub seg: [u8; 3],
    pub over: [u8; 3],
    pub line: [u8; 3],
    pub main: [u8; 3],
    pub dim: [u8; 3],
}

pub const ACCENT: [u8; 3] = [108, 99, 232];

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette { bg: [30, 29, 35], side: [39, 37, 46], card: [42, 41, 49], seg: [30, 29, 35], over: [58, 55, 68], line: [64, 61, 76], main: [240, 238, 242], dim: [150, 146, 164] }
    } else {
        Palette { bg: [242, 241, 247], side: [232, 230, 241], card: [255, 255, 255], seg: [238, 237, 244], over: [228, 226, 240], line: [216, 213, 230], main: [32, 30, 40], dim: [120, 116, 136] }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render(w: f32, h: f32, s: f32, dark: bool, c: &Config, tab: usize, items: &[Item], hover: Option<Hit>, fonts: &Fonts) -> Pixmap {
    let pm = Pixmap::new((w * s).round().max(1.0) as u32, (h * s).round().max(1.0) as u32).unwrap();
    let mut cv = Canvas { pm, s, fonts };

    let Palette { bg, side, card, seg, over, line, main, dim } = palette(dark);
    let accent = ACCENT;

    cv.pm.fill(Color::from_rgba8(bg[0], bg[1], bg[2], 255));
    cv.rect((0.0, 0.0, SIDE, h), 0.0, side);

    // «светофор»
    let lights = [
        (22.0, Hit::Close, [255, 95, 87]),
        (42.0, Hit::Minimize, [40, 200, 64]),
        (62.0, Hit::Maximize, [254, 188, 46]),
    ];
    let group_hover = matches!(hover, Some(Hit::Close | Hit::Minimize | Hit::Maximize));
    for (x, kind, col) in lights {
        cv.dot(x, 22.0, 6.5, [col[0], col[1], col[2], 255]);
        if group_hover {
            let ts = Transform::from_scale(s, s);
            let ink = solid(0, 0, 0, 140);
            let mut p = PathBuilder::new();
            match kind {
                Hit::Close => {
                    p.move_to(x - 2.6, 19.4);
                    p.line_to(x + 2.6, 24.6);
                    p.move_to(x + 2.6, 19.4);
                    p.line_to(x - 2.6, 24.6);
                }
                Hit::Minimize => {
                    p.move_to(x - 3.4, 22.0);
                    p.line_to(x + 3.4, 22.0);
                }
                _ => {
                    p.move_to(x - 3.2, 22.0);
                    p.line_to(x + 3.2, 22.0);
                    p.move_to(x, 18.8);
                    p.line_to(x, 25.2);
                }
            }
            stroke(&mut cv.pm, &p.finish().unwrap(), &ink, 1.3, ts);
        }
    }
    cv.text("Настройки", SIDE + (w - SIDE) / 2.0, 22.0, 13.5, true, main, Align::Center);

    // вкладки слева
    for (i, (name, y)) in [("Оформление", 56.0), ("Кнопки", 94.0)].into_iter().enumerate() {
        let on = i == tab;
        if on || hover == Some(Hit::Tab(i)) {
            cv.rect((14.0, y, SIDE - 28.0, 32.0), 8.0, if on { accent } else { over });
        }
        cv.text(name, 28.0, y + 16.0, 13.5, on, if on { [255, 255, 255] } else { main }, Align::Left);
    }
    if hover == Some(Hit::Reset) {
        cv.rect((14.0, H - 52.0, SIDE - 28.0, 32.0), 8.0, over);
    }
    cv.text("Сбросить оформление", 24.0, H - 36.0, 12.0, false, dim, Align::Left);

    let (x, cw) = content_x(w);
    if tab == 1 {
        buttons_tab(&mut cv, w, &palette(dark), c, items, hover);
        return cv.pm;
    }
    for (title, y) in [("ТЕМА", 62.0), ("АНИМАЦИЯ", 144.0), ("ПАНЕЛЬ", 274.0)] {
        cv.text(title, x + 4.0, y, 11.0, true, dim, Align::Left);
    }
    for r in [(x, 76.0, cw, 50.0), (x, 158.0, cw, 96.0), (x, 288.0, cw, 176.0), (x, 488.0, cw, 46.0)] {
        cv.rect(r, 14.0, card);
    }

    // переключатели из нескольких вариантов
    let theme = THEMES.iter().position(|t| *t == c.theme).unwrap_or(2);
    let anim = ANIMS.iter().position(|a| *a == c.anim).unwrap_or(0);
    let groups: [(f32, &[&str], usize, fn(usize) -> Hit); 2] = [
        (86.0, &["Тёмная", "Светлая", "Как в системе"], theme, Hit::Theme),
        (168.0, &["Плавная", "Пружина", "Каскад", "Нет"], anim, Hit::Anim),
    ];
    for (y, names, selected, make) in groups {
        cv.rect((x + 10.0, y - 2.0, cw - 20.0, 34.0), 10.0, seg);
        for (i, r) in segments(w, y, names.len()).enumerate() {
            let on = i == selected;
            if on || hover == Some(make(i)) {
                cv.rect((r.0, r.1, r.2, r.3), 8.0, if on { accent } else { over });
            }
            let col = if on { [255, 255, 255] } else { main };
            cv.text(names[i], r.0 + r.2 / 2.0, y + 15.0, 13.0, on, col, Align::Center);
        }
    }

    // ползунки
    for sl in crate::config::SLIDERS {
        let (tx, ty, len) = track(w, sl);
        let (min, max, _) = sl.range();
        let v = c.get(sl);
        let (name, value) = match sl {
            Slider::Speed => ("Скорость", format!("{v:.1}x")),
            Slider::Size => ("Размер", format!("{v:.0}%")),
            Slider::Spacing => ("Расстояние кнопок", format!("{v:.0}")),
            Slider::Opacity => ("Непрозрачность", format!("{v:.0}%")),
            Slider::Zoom => ("Увеличение значков", format!("{v:.0}%")),
        };
        let q = (v - min) / (max - min);
        cv.text(name, x + 16.0, ty, 13.5, false, main, Align::Left);
        cv.text(&value, x + cw - 16.0, ty, 13.0, true, dim, Align::Right);
        cv.rect((tx, ty - 3.0, len, 6.0), 3.0, line);
        cv.rect((tx, ty - 3.0, (len * q).max(6.0), 6.0), 3.0, accent);
        let grow = if hover == Some(Hit::Slider(sl)) { 1.5 } else { 0.0 };
        let kx = tx + len * q;
        cv.dot(kx, ty + 1.0, 10.5 + grow, [0, 0, 0, 45]);
        cv.dot(kx, ty, 9.5 + grow, [255, 255, 255, 255]);
        cv.dot(kx, ty, 3.5, [accent[0], accent[1], accent[2], 255]);
    }

    // тумблер
    if hover == Some(Hit::Spin) {
        cv.rect((x, 488.0, cw, 46.0), 14.0, over);
    }
    cv.text("Звезда крутится при открытии", x + 16.0, 511.0, 13.5, false, main, Align::Left);
    let sx = x + cw - 58.0;
    cv.rect((sx, 500.0, 42.0, 22.0), 11.0, if c.spin { accent } else { line });
    cv.dot(sx + if c.spin { 31.0 } else { 11.0 }, 511.0, 8.5, [255, 255, 255, 255]);

    cv.text("Изменения применяются сразу", x + cw / 2.0, 560.0, 12.0, false, dim, Align::Center);
    cv.pm
}

fn buttons_tab(cv: &mut Canvas, w: f32, p: &Palette, c: &Config, items: &[Item], hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    let white = [255, 255, 255];
    cv.text("КАК ОТКРЫВАТЬ ПАПКИ", x + 4.0, 62.0, 11.0, true, p.dim, Align::Left);
    cv.rect((x, 76.0, cw, 50.0), 14.0, p.card);
    cv.rect((x + 10.0, 84.0, cw - 20.0, 34.0), 10.0, p.seg);
    for (i, r) in segments(w, 86.0, 2).enumerate() {
        let on = (i == 1) == c.in_app;
        if on || hover == Some(Hit::Mode(i)) {
            cv.rect(r, 8.0, if on { ACCENT } else { p.over });
        }
        let name = ["В проводнике", "В приложении"][i];
        cv.text(name, r.0 + r.2 / 2.0, 101.0, 13.0, on, if on { white } else { p.main }, Align::Center);
    }

    cv.text("СВОИ КНОПКИ", x + 4.0, 148.0, 11.0, true, p.dim, Align::Left);
    let count = items.len();
    cv.text(&format!("{count} из {MAX_CUSTOM}"), x + cw - 4.0, 148.0, 11.0, false, p.dim, Align::Right);
    cv.rect((x, 164.0, cw, 336.0), 14.0, p.card);
    if items.is_empty() {
        cv.text("Пока пусто. Добавьте папку или программу,", x + cw / 2.0, 318.0, 13.0, false, p.dim, Align::Center);
        cv.text("или перетащите файл прямо на панель.", x + cw / 2.0, 340.0, 13.0, false, p.dim, Align::Center);
    }
    for (i, item) in items.iter().enumerate() {
        let y = row_y(i);
        let kind = if item.kind == Kind::Folder { "папка" } else { "файл" };
        let name = cv.fit(item.name(), 13.5, false, cw - 210.0);
        cv.text(&name, x + 16.0, y + 12.0, 13.5, false, p.main, Align::Left);
        let path = cv.fit(&format!("{kind} · {}", item.path), 11.0, false, cw - 150.0);
        cv.text(&path, x + 16.0, y + 29.0, 11.0, false, p.dim, Align::Left);
        let icon = hover == Some(Hit::ChangeIcon(i));
        cv.rect((x + cw - 120.0, y + 5.0, 72.0, 28.0), 8.0, if icon { p.over } else { p.seg });
        cv.text("Значок", x + cw - 84.0, y + 19.0, 12.0, false, p.main, Align::Center);
        let del = hover == Some(Hit::Remove(i));
        cv.rect((x + cw - 42.0, y + 5.0, 30.0, 28.0), 8.0, if del { [232, 80, 80] } else { p.seg });
        cv.text("×", x + cw - 27.0, y + 18.0, 16.0, false, if del { white } else { p.main }, Align::Center);
    }
    if items.len() < MAX_CUSTOM {
        let half = (cw - 10.0) / 2.0;
        for (hit, bx, label) in [(Hit::AddFolder, x, "+ Папка"), (Hit::AddFile, x + half + 10.0, "+ Программа или файл")] {
            cv.rect((bx, 514.0, half, 36.0), 10.0, if hover == Some(hit) { [130, 122, 245] } else { ACCENT });
            cv.text(label, bx + half / 2.0, 532.0, 13.0, true, white, Align::Center);
        }
    }
    cv.text("Значок можно взять из PNG, ICO или EXE", x + cw / 2.0, 568.0, 12.0, false, p.dim, Align::Center);
}
