//! Окно настроек целиком: разметка, фигуры и текст.
use crate::config::{Config, Slider, ANIMS, THEMES};
use crate::actions::ACTIONS;
use crate::draw::{circle, fill, rrect, solid, stroke};
use crate::glass::{self, Glass, MATERIALS};
use crate::group_ui;
use crate::glyphs::{self, line_icon};
use crate::group_ui::STYLES;
use crate::items::{Item, Kind, MAX_GROUP, MAX_ITEMS};
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use tiny_skia::*;

/// Базовый размер окна в логических пикселях.
pub const W: f32 = 720.0;
pub const H: f32 = 680.0;
pub const TITLE_H: f32 = 44.0;
const SIDE: f32 = 176.0;
const ROW: f32 = 38.0;

pub struct Fonts {
    pub regular: FontVec,
    pub bold: FontVec,
}

/// Адрес кнопки: (номер мини-группы, номер пункта). Без группы — сама панель.
pub type Addr = (Option<usize>, usize);
/// Особый адрес: значок вместо звезды.
pub const STAR: Addr = (None, usize::MAX);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Main,        // «Оформление» или список кнопок
    Group(usize),
    Picker(Addr), // выбор значка
}

pub struct State<'a> {
    pub tab: usize,
    pub view: View,
    pub scroll: usize,
    pub items: &'a [Item],
    /// Что переименовываем и что уже набрано.
    pub editing: Option<(Addr, &'a str)>,
    /// Перетаскиваемая строка и куда она сейчас встанет.
    pub drag: Option<(usize, usize)>,
    /// Какая по счёту мини-группа выбрана на вкладке «Мини-группы».
    pub picked: usize,
    /// Открыто окно цвета: (акцент?, [тон, насыщенность, яркость]).
    pub colour: Option<(bool, [f32; 3])>,
    /// Значок вместо звезды.
    pub star: &'a str,
    /// Появление страницы 0..1.
    pub appear: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Close,
    Minimize,
    Maximize,
    Theme(usize),
    Anim(usize),
    StarAnim(usize),
    StarIdle(usize),
    StarPick,
    MenuAnim(usize),
    Notify,
    News,
    Sv,
    Hue,
    ColourPreset(usize),
    ColourOk,
    ColourCancel,
    Slider(Slider),
    Reset,
    Tab(usize),
    Mode(usize),
    Dock(usize),
    Material(usize),
    Unhide,
    Pick(bool), // соседняя группа
    Open(bool), // наведением?
    Swatch(bool, usize), // (акцент?, номер: 0 авто, последний — свой)
    LookSlider(bool),    // непрозрачность?
    ApplyAll,
    ResetLook,
    Update,
    Hide(usize),
    NewGroup,
    AddFolder,
    AddFile,
    AddLink,
    AddBuiltin,
    Row(usize),    // за эту область тянут
    Rename(Addr),
    Icon(Addr),
    Edit(usize),   // открыть мини-группу
    Remove(usize),
    Back,
    Style(usize),
    Glyph(usize),
    IconFile,
    IconDefault,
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
        Slider::Speed => 345.0,
        Slider::Size => 428.0,
        Slider::Spacing => 468.0,
        Slider::Opacity => 508.0,
        Slider::Zoom => 548.0,
        Slider::Round => 588.0,
        Slider::Blur => 182.0,
        Slider::Tint => 224.0,
        Slider::Refract => 266.0,
        Slider::Magnet => 368.0,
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

/// Ряд из `n` кнопок во всю ширину.
fn buttons(w: f32, y: f32, n: usize) -> impl Iterator<Item = R> {
    let (x, cw) = content_x(w);
    let each = (cw - 8.0 * (n - 1) as f32) / n as f32;
    (0..n).map(move |i| (x + i as f32 * (each + 8.0), y, each, 34.0))
}

/// Где на текущем экране список: (верх, сколько строк видно).
fn list_area(view: View) -> (f32, usize) {
    match view {
        View::Group(_) => (282.0, 5),
        _ => (84.0, 9),
    }
}

fn list<'a>(st: &State<'a>) -> (&'a [Item], Option<usize>) {
    match st.view {
        View::Group(g) => (st.items.get(g).map_or(&[][..], |i| &i.children), Some(g)),
        _ => (st.items, None),
    }
}

/// Сколько строк можно прокрутить.
pub fn max_scroll(st: &State) -> usize {
    if let View::Picker(_) = st.view {
        return glyphs::count().div_ceil(PICK_COLS).saturating_sub(PICK_ROWS);
    }
    list(st).0.len().saturating_sub(list_area(st.view).1)
}

/// Номер строки, над которой курсор при перетаскивании.
pub fn drop_row(st: &State, py: f32) -> usize {
    let (top, visible) = list_area(st.view);
    let row = ((py - top) / ROW).floor().clamp(0.0, visible as f32 - 1.0) as usize;
    (st.scroll + row).min(list(st).0.len().saturating_sub(1))
}

pub const PRESETS: [[u8; 3]; 9] = [
    [250, 250, 252], [28, 28, 32], [204, 22, 48], [108, 99, 232], [40, 120, 230],
    [20, 160, 150], [60, 160, 80], [240, 150, 40], [225, 80, 150],
];
const PICK_COLS: usize = 8;
const PICK_ROWS: usize = 5;

/// Номера кнопок-групп на панели и та, что выбрана.
pub fn groups(st: &State) -> (Vec<usize>, Option<usize>) {
    let all: Vec<usize> = (0..st.items.len()).filter(|&i| st.items[i].kind == Kind::Group).collect();
    let chosen = all.get(st.picked.min(all.len().saturating_sub(1))).copied();
    (all, chosen)
}

fn look_track(w: f32, alpha: bool) -> (f32, f32, f32) {
    let (x, cw) = content_x(w);
    (x + 190.0, if alpha { 442.0 } else { 410.0 }, cw - 280.0)
}

fn look_range(alpha: bool) -> (f32, f32) {
    if alpha { (30.0, 100.0) } else { (0.0, 100.0) }
}

/// Значение ползунка оформления по положению курсора, шаг 5.
pub fn look_value(w: f32, alpha: bool, px: f32) -> u8 {
    let (tx, _, len) = look_track(w, alpha);
    let (min, max) = look_range(alpha);
    let v = min + ((px - tx) / len).clamp(0.0, 1.0) * (max - min);
    ((v / 5.0).round() * 5.0) as u8
}

fn swatch(w: f32, accent: bool, i: usize) -> R {
    let (x, cw) = content_x(w);
    let each = cw / (PRESETS.len() + 2) as f32;
    (x + i as f32 * each + (each - 28.0) / 2.0, if accent { 352.0 } else { 296.0 }, 28.0, 28.0)
}

fn glyph_cell(w: f32, i: usize) -> R {
    let (x, cw) = content_x(w);
    let each = (cw - 24.0) / PICK_COLS as f32;
    (x + 12.0 + (i % PICK_COLS) as f32 * each + 3.0, 128.0 + (i / PICK_COLS) as f32 * 54.0, each - 6.0, 48.0)
}

pub fn hsv_to_rgb([h, s, v]: [f32; 3]) -> [u8; 3] {
    let k = |n: f32| {
        let k = (n + h * 6.0) % 6.0;
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    [k(5.0), k(3.0), k(1.0)]
}

pub fn rgb_to_hsv(c: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, if max == 0.0 { 0.0 } else { d / max }, max]
}

pub fn parse_hex(t: &str) -> Option<[u8; 3]> {
    let t = t.trim().trim_start_matches('#');
    if t.len() != 6 || !t.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(t, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

const MODAL_W: f32 = 372.0;
const MODAL_H: f32 = 430.0;

fn modal(w: f32) -> (f32, f32) {
    ((w - MODAL_W) / 2.0, (H - MODAL_H) / 2.0)
}

fn sv_area(w: f32) -> R {
    let (x, y) = modal(w);
    (x + 20.0, y + 52.0, MODAL_W - 40.0, 180.0)
}

fn hue_area(w: f32) -> R {
    let (x, y) = modal(w);
    (x + 20.0, y + 248.0, MODAL_W - 40.0, 18.0)
}

fn colour_preset(w: f32, i: usize) -> R {
    let (x, y) = modal(w);
    let each = (MODAL_W - 40.0) / PRESETS.len() as f32;
    (x + 20.0 + i as f32 * each + (each - 26.0) / 2.0, y + 342.0, 26.0, 26.0)
}

/// Новый цвет по положению курсора в квадрате или на полосе тона.
pub fn drag_colour(w: f32, hue: bool, mut hsv: [f32; 3], px: f32, py: f32) -> [f32; 3] {
    let (x, y, rw, rh) = if hue { hue_area(w) } else { sv_area(w) };
    let u = ((px - x) / rw).clamp(0.0, 1.0);
    if hue {
        hsv[0] = u.min(0.999);
    } else {
        hsv[1] = u;
        hsv[2] = 1.0 - ((py - y) / rh).clamp(0.0, 1.0);
    }
    hsv
}

/// Все активные области окна. Та, что раньше в списке, важнее.
fn areas(w: f32, st: &State) -> Vec<(Hit, R)> {
    let mut v = vec![
        (Hit::Close, (12.0, 12.0, 20.0, 20.0)),
        (Hit::Minimize, (32.0, 12.0, 20.0, 20.0)),
        (Hit::Maximize, (52.0, 12.0, 20.0, 20.0)),
        (Hit::Tab(0), (14.0, 56.0, SIDE - 28.0, 32.0)),
        (Hit::Tab(2), (14.0, 94.0, SIDE - 28.0, 32.0)),
        (Hit::Tab(3), (14.0, 132.0, SIDE - 28.0, 32.0)),
        (Hit::Tab(1), (14.0, 170.0, SIDE - 28.0, 32.0)),
        (Hit::Tab(4), (14.0, 208.0, SIDE - 28.0, 32.0)),
        (Hit::Tab(5), (14.0, 246.0, SIDE - 28.0, 32.0)),
        (Hit::Reset, (14.0, H - 52.0, SIDE - 28.0, 32.0)),
        (Hit::Update, (14.0, H - 88.0, SIDE - 28.0, 32.0)),
    ];
    let (x, cw) = content_x(w);
    if st.colour.is_some() {
        v.truncate(3); // только кружки заголовка
        let (mx, my) = modal(w);
        v.push((Hit::Sv, sv_area(w)));
        v.push((Hit::Hue, hue_area(w)));
        v.extend((0..PRESETS.len()).map(|i| (Hit::ColourPreset(i), colour_preset(w, i))));
        v.push((Hit::ColourCancel, (mx + 20.0, my + 382.0, 160.0, 34.0)));
        v.push((Hit::ColourOk, (mx + MODAL_W - 180.0, my + 382.0, 160.0, 34.0)));
        return v;
    }
    if let View::Picker(_) = st.view {
        v.push((Hit::Back, (x, 56.0, 90.0, 30.0)));
        let first = st.scroll * PICK_COLS;
        let shown = first..glyphs::count().min(first + PICK_COLS * PICK_ROWS);
        v.extend(shown.map(|i| (Hit::Glyph(i), glyph_cell(w, i - first))));
        let mut b = buttons(w, 420.0, 2);
        v.extend(b.next().map(|r| (Hit::IconFile, r)));
        v.extend(b.next().map(|r| (Hit::IconDefault, r)));
        return v;
    }
    if st.tab == 5 {
        v.extend(buttons(w, 214.0, 1).map(|r| (Hit::StarPick, (r.0 + 14.0, r.1, r.2 - 28.0, r.3))));
        v.extend(segments(w, 290.0, 3).enumerate().map(|(i, r)| (Hit::StarAnim(i), r)));
        v.extend(segments(w, 326.0, 3).enumerate().map(|(i, r)| (Hit::StarAnim(i + 3), r)));
        v.extend(segments(w, 402.0, 4).enumerate().map(|(i, r)| (Hit::StarIdle(i), r)));
        return v;
    }
    if st.tab == 0 {
        v.extend(segments(w, 86.0, 3).enumerate().map(|(i, r)| (Hit::Theme(i), r)));
        v.extend(segments(w, 166.0, 2).enumerate().map(|(i, r)| (Hit::Dock(i), r)));
        v.extend(segments(w, 248.0, 4).enumerate().map(|(i, r)| (Hit::Anim(i), r)));
        v.extend(segments(w, 284.0 - 0.0, 3).enumerate().map(|(i, r)| (Hit::Anim(i + 4), r)));
        for s in crate::config::LOOK {
            let (tx, ty, len) = track(w, s);
            v.push((Hit::Slider(s), (tx - 10.0, ty - 14.0, len + 20.0, 28.0)));
        }
        return v;
    }
    if st.tab == 2 {
        v.extend(segments(w, 86.0, 4).enumerate().map(|(i, r)| (Hit::Material(i), r)));
        for s in crate::config::EFFECTS {
            let (tx, ty, len) = track(w, s);
            v.push((Hit::Slider(s), (tx - 10.0, ty - 14.0, len + 20.0, 28.0)));
        }
        return v;
    }
    if st.tab == 4 {
        v.extend(segments(w, 86.0, 3).enumerate().map(|(i, r)| (Hit::Hide(i), r)));
        v.push((Hit::Notify, (x, 376.0, cw, 40.0)));
        v.push((Hit::News, (x, 420.0, cw, 40.0)));
        return v;
    }
    if st.tab == 3 {
        if groups(st).1.is_none() {
            v.extend(buttons(w, 180.0, 1).map(|r| (Hit::NewGroup, r)));
            return v;
        }
        let (x, cw) = content_x(w);
        v.push((Hit::Pick(false), (x + 8.0, 70.0, 40.0, 30.0)));
        v.push((Hit::Pick(true), (x + cw - 48.0, 70.0, 40.0, 30.0)));
        v.extend(segments(w, 127.0, 2).enumerate().map(|(i, r)| (Hit::Open(i == 1), r)));
        v.extend(segments(w, 181.0, 5).enumerate().map(|(i, r)| (Hit::MenuAnim(i), r)));
        v.extend(segments(w, 235.0, 5).enumerate().map(|(i, r)| (Hit::Style(i), r)));
        if groups(st).1.is_some_and(|g| st.items[g].style == group_ui::OWN) {
            for accent in [false, true] {
                v.extend((0..PRESETS.len() + 2).map(|i| (Hit::Swatch(accent, i), swatch(w, accent, i))));
            }
        }
        for alpha in [false, true] {
            let (tx, ty, len) = look_track(w, alpha);
            v.push((Hit::LookSlider(alpha), (tx - 10.0, ty - 14.0, len + 20.0, 28.0)));
        }
        let mut low = buttons(w, 624.0, 2);
        v.extend(low.next().map(|r| (Hit::ApplyAll, r)));
        v.extend(low.next().map(|r| (Hit::ResetLook, r)));
        return v;
    }
    let (items, group) = list(st);
    let (top, visible) = list_area(st.view);
    for (row, (i, item)) in items.iter().enumerate().skip(st.scroll).take(visible).enumerate() {
        let y = top + row as f32 * ROW;
        v.push((Hit::Icon((group, i)), (x + 30.0, y + 3.0, 32.0, 32.0)));
        v.push((Hit::Rename((group, i)), (x + 68.0, y + 3.0, cw - 210.0, 32.0)));
        if item.kind == Kind::Group {
            v.push((Hit::Edit(i), (x + cw - 134.0, y + 5.0, 84.0, 28.0)));
        }
        v.push((Hit::Remove(i), (x + cw - 42.0, y + 5.0, 30.0, 28.0)));
        v.push((Hit::Row(i), (x, y, cw, ROW)));
    }
    if let View::Group(g) = st.view {
        v.push((Hit::Back, (x, 52.0, 90.0, 30.0)));
        v.push((Hit::Rename((None, g)), (x + 58.0, 98.0, cw - 190.0, 34.0)));
        v.push((Hit::Icon((None, g)), (x + 10.0, 95.0, 40.0, 40.0)));
        v.extend(segments(w, 188.0, 5).enumerate().map(|(i, r)| (Hit::Style(i), r)));
        let source = st.items.get(g).map_or("", |i| i.path.as_str());
        if !source.is_empty() {
            v.extend(buttons(w, 560.0, 1).map(|r| (Hit::Unhide, r)));
        } else if items.len() < MAX_GROUP {
            let hits = [Hit::AddFile, Hit::AddFolder, Hit::AddLink, Hit::AddBuiltin];
            v.extend(hits.into_iter().zip(buttons(w, 482.0, 4)));
        }
    } else {
        if items.len() < MAX_ITEMS {
            let hits = [Hit::NewGroup, Hit::AddFile, Hit::AddFolder, Hit::AddLink, Hit::AddBuiltin];
            v.extend(hits.into_iter().zip(buttons(w, 450.0, 5)));
        }
        v.extend(segments(w, 522.0, 2).enumerate().map(|(i, r)| (Hit::Mode(i), r)));
    }
    v
}

pub fn hit(w: f32, st: &State, px: f32, py: f32) -> Option<Hit> {
    areas(w, st)
        .into_iter()
        .find(|(_, (x, y, rw, rh))| px >= *x && px < x + rw && py >= *y && py < y + rh)
        .map(|a| a.0)
}

/// Нажатие на выбор или переключатель оформления.
pub fn apply(c: &mut Config, hit: Hit) {
    match hit {
        Hit::Theme(i) => c.theme = THEMES[i],
        Hit::Anim(i) => c.anim = ANIMS[i],
        Hit::StarAnim(i) => c.star_anim = i,
        Hit::StarIdle(i) => c.star_idle = i,
        Hit::Notify => c.notify = !c.notify,
        Hit::News => c.news = !c.news,
        Hit::Mode(i) => c.in_app = i == 1,
        Hit::Dock(i) => c.dock = i == 1,
        Hit::Material(i) => c.glass = i,
        Hit::Hide(i) => c.hide = i,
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

    /// Карточка: мягкая тень, тонкая рамка и заливка.
    pub fn card(&mut self, r: R, p: &Palette) {
        let ts = Transform::from_scale(self.s, self.s);
        for i in 1..4 {
            let g = i as f32;
            fill(&mut self.pm, &rrect(r.0 - g, r.1 - g + 2.0, r.2 + g * 2.0, r.3 + g * 2.0, 14.0 + g), &solid(0, 0, 0, 10), ts);
        }
        self.rect(r, 14.0, p.line);
        self.rect((r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), 13.0, p.card);
    }

    /// Выбранный элемент: акцентный градиент.
    pub fn accent(&mut self, r: R, radius: f32) {
        let ts = Transform::from_scale(self.s, self.s);
        let paint = crate::draw::vgrad(r.1, r.1 + r.3, &[(0.0, [132, 118, 246, 255]), (1.0, [96, 80, 222, 255])]);
        fill(&mut self.pm, &rrect(r.0, r.1, r.2, r.3, radius), &paint, ts);
    }

    pub fn dot(&mut self, x: f32, y: f32, r: f32, c: [u8; 4]) {
        let ts = Transform::from_scale(self.s, self.s);
        fill(&mut self.pm, &circle(x, y, r), &solid(c[0], c[1], c[2], c[3]), ts);
    }

    fn line_icon(&mut self, n: usize, cx: f32, cy: f32, size: f32, color: [u8; 3]) {
        let side = (size * self.s).round().max(1.0);
        let ic = line_icon(n, side as u32, color);
        let (x, y) = ((cx * self.s - side / 2.0).round(), (cy * self.s - side / 2.0).round());
        self.pm.draw_pixmap(x as i32, y as i32, ic.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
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
    #[allow(clippy::too_many_arguments)]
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
const WHITE: [u8; 3] = [255, 255, 255];
const RED: [u8; 3] = [232, 80, 80];

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette { bg: [30, 29, 35], side: [39, 37, 46], card: [42, 41, 49], seg: [30, 29, 35], over: [58, 55, 68], line: [64, 61, 76], main: [240, 238, 242], dim: [150, 146, 164] }
    } else {
        Palette { bg: [242, 241, 247], side: [232, 230, 241], card: [255, 255, 255], seg: [238, 237, 244], over: [228, 226, 240], line: [216, 213, 230], main: [32, 30, 40], dim: [120, 116, 136] }
    }
}

/// `w`, `h` — размер окна в логических пикселях, `s` — масштаб.
/// `images` — картинки для строк текущего списка (по номеру пункта).
#[allow(clippy::too_many_arguments)]
pub fn render(w: f32, h: f32, s: f32, dark: bool, c: &Config, st: &State, images: &[Option<Pixmap>], hover: Option<Hit>, fonts: &Fonts) -> Pixmap {
    let pm = Pixmap::new((w * s).round().max(1.0) as u32, (h * s).round().max(1.0) as u32).unwrap();
    let mut cv = Canvas { pm, s, fonts };
    let p = palette(dark);

    cv.pm.fill(Color::from_rgba8(p.bg[0], p.bg[1], p.bg[2], 255));
    cv.rect((0.0, 0.0, SIDE, h), 0.0, p.side);
    title_bar(&mut cv, w, &p, hover);

    let tabs = [(0, "Оформление", 20, 56.0), (2, "Стекло", 12, 94.0), (3, "Мини-группы", 23, 132.0), (1, "Кнопки", 2, 170.0), (4, "Поведение", 7, 208.0), (5, "Звезда", 5, 246.0)];
    for (i, name, glyph, y) in tabs {
        let on = i == st.tab;
        if on {
            cv.accent((14.0, y, SIDE - 28.0, 32.0), 10.0);
        } else if hover == Some(Hit::Tab(i)) {
            cv.rect((14.0, y, SIDE - 28.0, 32.0), 10.0, p.over);
        }
        let ink = if on { WHITE } else { p.main };
        cv.line_icon(glyph, 32.0, y + 16.0, 16.0, if on { WHITE } else { p.dim });
        cv.text(name, 48.0, y + 16.0, 13.5, on, ink, Align::Left);
    }
    if hover == Some(Hit::Update) {
        cv.rect((14.0, H - 88.0, SIDE - 28.0, 32.0), 8.0, p.over);
    }
    cv.text(concat!("Обновления · ", env!("CARGO_PKG_VERSION")), 24.0, H - 72.0, 12.0, false, p.dim, Align::Left);
    if hover == Some(Hit::Reset) {
        cv.rect((14.0, H - 52.0, SIDE - 28.0, 32.0), 8.0, p.over);
    }
    cv.text("Сбросить оформление", 24.0, H - 36.0, 12.0, false, p.dim, Align::Left);

    match (st.tab, st.view) {
        (_, View::Picker(_)) => picker(&mut cv, w, &p, st.scroll, hover),
        (5, _) => star_tab(&mut cv, w, &p, c, st, images, hover),
        (0, _) => look_tab(&mut cv, w, &p, c, hover),
        (2, _) => glass_tab(&mut cv, w, &p, c, dark, hover),
        (4, _) => behaviour_tab(&mut cv, w, &p, c, hover),
        (3, _) => menus_tab(&mut cv, w, &p, c, st, hover),
        _ => list_view(&mut cv, w, &p, c, st, images, hover),
    }
    if st.appear < 1.0 {
        reveal(&mut cv, st.appear, p.bg);
    }
    if let Some((accent, hsv)) = st.colour {
        colour_modal(&mut cv, w, &p, accent, hsv, hover);
    }
    cv.pm
}

/// Страница всплывает снизу и проявляется.
fn reveal(cv: &mut Canvas, t: f32, bg: [u8; 3]) {
    let e = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
    let (pw, ph) = (cv.pm.width() as usize, cv.pm.height() as usize);
    let (x0, y0) = ((SIDE * cv.s) as usize, (TITLE_H * cv.s) as usize);
    let shift = ((1.0 - e) * 18.0 * cv.s) as usize;
    let data = cv.pm.data_mut();
    for y in (y0..ph).rev() {
        for x in x0..pw {
            let to = (y * pw + x) * 4;
            let from = y.checked_sub(shift).filter(|&v| v >= y0).map(|v| (v * pw + x) * 4);
            for k in 0..3 {
                let v = from.map_or(bg[k], |f| data[f + k]);
                data[to + k] = (bg[k] as f32 + (v as f32 - bg[k] as f32) * e) as u8;
            }
        }
    }
}

/// Своё окно выбора цвета поверх настроек.
fn colour_modal(cv: &mut Canvas, w: f32, p: &Palette, accent: bool, hsv: [f32; 3], hover: Option<Hit>) {
    // затемняем всё, что сзади
    for px in cv.pm.data_mut().chunks_exact_mut(4) {
        for k in 0..3 {
            px[k] = (px[k] as u32 * 45 / 100) as u8;
        }
    }
    let (x, y) = modal(w);
    let ts = Transform::from_scale(cv.s, cv.s);
    for i in 1..8 {
        let g = i as f32 * 2.0;
        fill(&mut cv.pm, &rrect(x - g, y - g + 6.0, MODAL_W + g * 2.0, MODAL_H + g * 2.0, 20.0 + g), &solid(0, 0, 0, 16), ts);
    }
    cv.rect((x, y, MODAL_W, MODAL_H), 20.0, p.card);
    cv.text(if accent { "Цвет акцента" } else { "Цвет фона" }, x + MODAL_W / 2.0, y + 27.0, 15.0, true, p.main, Align::Center);

    // квадрат насыщенности и яркости
    let (sx, sy, sw, sh) = sv_area(w);
    let pure = hsv_to_rgb([hsv[0], 1.0, 1.0]);
    let (pw, ph) = ((sw * cv.s) as u32, (sh * cv.s) as u32);
    if let Some(mut pm) = Pixmap::new(pw.max(1), ph.max(1)) {
        for (i, px) in pm.data_mut().chunks_exact_mut(4).enumerate() {
            let u = (i as u32 % pw) as f32 / pw as f32;
            let v = 1.0 - (i as u32 / pw) as f32 / ph as f32;
            for k in 0..3 {
                px[k] = ((255.0 + (pure[k] as f32 - 255.0) * u) * v) as u8;
            }
            px[3] = 255;
        }
        round_blit(cv, &pm, (sx, sy, sw, sh), 12.0);
    }
    // полоса тона
    let (hx, hy, hw, hh) = hue_area(w);
    let (pw, ph) = ((hw * cv.s) as u32, (hh * cv.s) as u32);
    if let Some(mut pm) = Pixmap::new(pw.max(1), ph.max(1)) {
        for (i, px) in pm.data_mut().chunks_exact_mut(4).enumerate() {
            let c = hsv_to_rgb([(i as u32 % pw) as f32 / pw as f32, 1.0, 1.0]);
            px.copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
        round_blit(cv, &pm, (hx, hy, hw, hh), 9.0);
    }
    let now = hsv_to_rgb(hsv);
    for (cx, cy, r) in [(sx + hsv[1] * sw, sy + (1.0 - hsv[2]) * sh, 9.0), (hx + hsv[0] * hw, hy + hh / 2.0, 11.0)] {
        cv.dot(cx, cy + 1.0, r + 1.0, [0, 0, 0, 90]);
        cv.dot(cx, cy, r, [255, 255, 255, 255]);
        let inner = if r > 10.0 { hsv_to_rgb([hsv[0], 1.0, 1.0]) } else { now };
        cv.dot(cx, cy, r - 3.0, [inner[0], inner[1], inner[2], 255]);
    }

    // образец и код цвета
    cv.rect((x + 20.0, y + 282.0, 72.0, 42.0), 12.0, p.line);
    cv.rect((x + 22.0, y + 284.0, 68.0, 38.0), 10.0, now);
    cv.text(&format!("#{:02X}{:02X}{:02X}", now[0], now[1], now[2]), x + 108.0, y + 294.0, 16.0, true, p.main, Align::Left);
    cv.text("Ctrl+V вставит код цвета", x + 108.0, y + 314.0, 11.5, false, p.dim, Align::Left);
    for (i, c) in PRESETS.iter().enumerate() {
        let (cx, cy, cw, ch) = colour_preset(w, i);
        let ring = if hover == Some(Hit::ColourPreset(i)) { ACCENT } else { p.line };
        cv.rect((cx - 2.0, cy - 2.0, cw + 4.0, ch + 4.0), 15.0, ring);
        cv.rect((cx, cy, cw, ch), 13.0, *c);
    }
    let cancel = if hover == Some(Hit::ColourCancel) { p.over } else { p.seg };
    button(cv, (x + 20.0, y + 382.0, 160.0, 34.0), "Отмена", cancel, p.main);
    cv.accent((x + MODAL_W - 180.0, y + 382.0, 160.0, 34.0), 10.0);
    cv.text("Готово", x + MODAL_W - 100.0, y + 399.0, 12.5, true, WHITE, Align::Center);
}

/// Кладёт картинку, обрезав углы.
fn round_blit(cv: &mut Canvas, pm: &Pixmap, r: R, radius: f32) {
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.shader = Pattern::new(
        pm.as_ref(),
        SpreadMode::Pad,
        FilterQuality::Nearest,
        1.0,
        Transform::from_row(1.0 / cv.s, 0.0, 0.0, 1.0 / cv.s, r.0, r.1),
    );
    fill(&mut cv.pm, &rrect(r.0, r.1, r.2, r.3, radius), &paint, Transform::from_scale(cv.s, cv.s));
}

fn star_tab(cv: &mut Canvas, w: f32, p: &Palette, c: &Config, st: &State, images: &[Option<Pixmap>], hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    caption(cv, w, p, 62.0, "ЗНАЧОК КНОПКИ МЕНЮ");
    cv.card((x, 76.0, cw, 184.0), p);
    let cx = x + cw / 2.0;
    cv.accent((cx - 46.0, 96.0, 92.0, 92.0), 46.0);
    let own = st.star.strip_prefix("glyph:").and_then(|n| n.parse::<usize>().ok());
    if let Some(g) = own {
        cv.line_icon(g, cx, 142.0, 44.0, WHITE);
    } else if let Some(img) = images.first().and_then(|i| i.as_ref()).filter(|_| !st.star.is_empty()) {
        let k = 52.0 * cv.s / img.width().max(img.height()) as f32;
        let tr = Transform::from_row(k, 0.0, 0.0, k, (cx - 26.0) * cv.s, 116.0 * cv.s);
        let pp = PixmapPaint { quality: FilterQuality::Bicubic, ..PixmapPaint::default() };
        cv.pm.draw_pixmap(0, 0, img.as_ref(), &pp, tr, None);
    } else {
        let ic = crate::draw::icon(0, 1.9 * cv.s);
        let at = (cx * cv.s - ic.width() as f32 / 2.0, 142.0 * cv.s - ic.height() as f32 / 2.0);
        cv.pm.draw_pixmap(at.0 as i32, at.1 as i32, ic.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    for r in buttons(w, 214.0, 1).map(|r| (r.0 + 14.0, r.1, r.2 - 28.0, r.3)) {
        button(cv, r, "Заменить на свой значок", if hover == Some(Hit::StarPick) { p.over } else { p.seg }, p.main);
    }

    caption(cv, w, p, 272.0, "АНИМАЦИЯ ПРИ ОТКРЫТИИ");
    cv.card((x, 282.0, cw, 82.0), p);
    let names = ["Нет", "Вращение", "Пульс", "Прыжок", "Качание", "Переворот"];
    for (row, part) in names.chunks(3).enumerate() {
        let selected = c.star_anim.checked_sub(row * 3).unwrap_or(9);
        let make: fn(usize) -> Hit = if row == 0 { Hit::StarAnim } else { |i| Hit::StarAnim(i + 3) };
        segmented(cv, w, p, 290.0 + row as f32 * 36.0, part, selected, hover, make);
    }
    caption(cv, w, p, 384.0, "АНИМАЦИЯ В ПОКОЕ");
    cv.card((x, 394.0, cw, 48.0), p);
    segmented(cv, w, p, 402.0, &["Нет", "Дыхание", "Вращение", "Мерцание"], c.star_idle, hover, Hit::StarIdle);
    cv.text("Значок можно взять из набора или из любой своей картинки", cx, 470.0, 12.0, false, p.dim, Align::Center);
}

fn title_bar(cv: &mut Canvas, w: f32, p: &Palette, hover: Option<Hit>) {
    // «светофор»
    let lights = [
        (22.0, Hit::Close, [255, 95, 87]),
        (42.0, Hit::Minimize, [40, 200, 64]),
        (62.0, Hit::Maximize, [254, 188, 46]),
    ];
    let group_hover = matches!(hover, Some(Hit::Close | Hit::Minimize | Hit::Maximize));
    for (x, kind, col) in lights {
        cv.dot(x, 22.0, 6.5, [col[0], col[1], col[2], 255]);
        if !group_hover {
            continue;
        }
        let ts = Transform::from_scale(cv.s, cv.s);
        let mut path = PathBuilder::new();
        match kind {
            Hit::Close => {
                path.move_to(x - 2.6, 19.4);
                path.line_to(x + 2.6, 24.6);
                path.move_to(x + 2.6, 19.4);
                path.line_to(x - 2.6, 24.6);
            }
            Hit::Minimize => {
                path.move_to(x - 3.4, 22.0);
                path.line_to(x + 3.4, 22.0);
            }
            _ => {
                path.move_to(x - 3.2, 22.0);
                path.line_to(x + 3.2, 22.0);
                path.move_to(x, 18.8);
                path.line_to(x, 25.2);
            }
        }
        if let Some(path) = path.finish() {
            stroke(&mut cv.pm, &path, &solid(0, 0, 0, 140), 1.3, ts);
        }
    }
    cv.text("Настройки", SIDE + (w - SIDE) / 2.0, 22.0, 13.5, true, p.main, Align::Center);
}

#[allow(clippy::too_many_arguments)]
fn segmented(cv: &mut Canvas, w: f32, p: &Palette, y: f32, names: &[&str], selected: usize, hover: Option<Hit>, make: fn(usize) -> Hit) {
    let (x, cw) = content_x(w);
    cv.rect((x + 10.0, y - 2.0, cw - 20.0, 34.0), 10.0, p.seg);
    for (i, r) in segments(w, y, names.len()).enumerate() {
        let on = i == selected;
        if on {
            cv.accent(r, 8.0);
        } else if hover == Some(make(i)) {
            cv.rect(r, 8.0, p.over);
        }
        cv.text(names[i], r.0 + r.2 / 2.0, y + 15.0, 13.0, on, if on { WHITE } else { p.main }, Align::Center);
    }
}

fn caption(cv: &mut Canvas, w: f32, p: &Palette, y: f32, text: &str) {
    cv.text(text, content_x(w).0 + 4.0, y, 11.0, true, p.dim, Align::Left);
}

fn slider(cv: &mut Canvas, w: f32, p: &Palette, c: &Config, sl: Slider, hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    let (tx, ty, len) = track(w, sl);
    let (min, max, _) = sl.range();
    let v = c.get(sl);
    let (name, value) = match sl {
        Slider::Speed => ("Скорость", format!("{v:.1}x")),
        Slider::Size => ("Размер", format!("{v:.0}%")),
        Slider::Spacing => ("Расстояние кнопок", format!("{v:.0}")),
        Slider::Opacity => ("Непрозрачность", format!("{v:.0}%")),
        Slider::Zoom => ("Увеличение значков", format!("{v:.0}%")),
        Slider::Round => ("Скругление", format!("{v:.0}%")),
        Slider::Blur => ("Размытие", format!("{v:.0}%")),
        Slider::Tint => ("Затемнение", format!("{v:.0}%")),
        Slider::Refract => ("Преломление", format!("{v:.0}%")),
        Slider::Magnet => ("Прилипание", format!("{v:.0}%")),
    };
    let q = (v - min) / (max - min);
    cv.text(name, x + 16.0, ty, 13.5, false, p.main, Align::Left);
    cv.text(&value, x + cw - 16.0, ty, 13.0, true, p.dim, Align::Right);
    cv.rect((tx, ty - 3.0, len, 6.0), 3.0, p.line);
    cv.rect((tx, ty - 3.0, (len * q).max(6.0), 6.0), 3.0, ACCENT);
    let grow = if hover == Some(Hit::Slider(sl)) { 1.5 } else { 0.0 };
    let kx = tx + len * q;
    cv.dot(kx, ty + 1.0, 10.5 + grow, [0, 0, 0, 45]);
    cv.dot(kx, ty, 9.5 + grow, [255, 255, 255, 255]);
    cv.dot(kx, ty, 3.5, [ACCENT[0], ACCENT[1], ACCENT[2], 255]);
}

/// Пример стекла поверх цветного фона.
fn sample_glass(cv: &mut Canvas, x: f32, y: f32, width: f32, c: &Config, dark: bool) {
    let s = cv.s;
    let (pw, ph) = ((width * s).round() as u32, (170.0 * s).round() as u32);
    let (Some(mut back), Some(mut out)) = (Pixmap::new(pw, ph), Pixmap::new(pw, ph)) else { return };
    let ts = Transform::from_scale(s, s);
    back.fill(Color::from_rgba8(40, 60, 90, 255));
    let colors = [[236, 120, 70], [70, 190, 170], [245, 205, 90], [150, 100, 230], [230, 80, 130]];
    for i in 0..14 {
        let col = colors[i % colors.len()];
        let (cx, cy) = (i as f32 * width / 13.0, 30.0 + ((i * 53) % 110) as f32);
        fill(&mut back, &circle(cx, cy, 26.0 + (i % 3) as f32 * 8.0), &solid(col[0], col[1], col[2], 255), ts);
        fill(&mut back, &rrect(cx, 0.0, 5.0, 170.0, 2.0), &solid(255, 255, 255, 90), ts);
    }
    out.draw_pixmap(0, 0, back.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let shape = rrect(width / 2.0 - 130.0, 45.0, 260.0, 80.0, 40.0 * c.round / 100.0 + 0.5);
    if c.glass > 0 {
        let g = Glass { material: c.glass, blur: c.blur / 100.0, tint: c.tint / 100.0, refract: c.refract / 100.0, dark };
        if let Some(px) = shape.transform(ts) {
            glass::paint(&mut out, &px, &back, g, s);
            // снаружи стекла оставляем фон
            let mut under = back;
            under.draw_pixmap(0, 0, out.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            out = under;
        }
    } else {
        fill(&mut out, &shape, &solid(90, 90, 180, 230), ts);
    }
    cv.pm.draw_pixmap((x * s) as i32, (y * s) as i32, out.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    cv.text(MATERIALS[c.glass.min(3)], x + width / 2.0, y + 85.0, 20.0, true, [255, 255, 255], Align::Center);
}

fn glass_tab(cv: &mut Canvas, w: f32, p: &Palette, c: &Config, dark: bool, hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    caption(cv, w, p, 62.0, "МАТЕРИАЛ ПАНЕЛИ");
    cv.card((x, 76.0, cw, 50.0), p);
    segmented(cv, w, p, 86.0, &MATERIALS, c.glass, hover, Hit::Material);
    caption(cv, w, p, 144.0, "СТЕКЛО");
    cv.card((x, 158.0, cw, 134.0), p);
    caption(cv, w, p, 328.0, "КУРСОР");
    cv.card((x, 344.0, cw, 48.0), p);
    for sl in crate::config::EFFECTS {
        slider(cv, w, p, c, sl, hover);
    }
    sample_glass(cv, x, 412.0, cw, c, dark);
    cv.text("Со стеклом панель не попадает на скриншоты и записи экрана —", x + cw / 2.0, 612.0, 12.0, false, p.dim, Align::Center);
    cv.text("так она видит, что под ней", x + cw / 2.0, 630.0, 12.0, false, p.dim, Align::Center);
}

fn menus_tab(cv: &mut Canvas, w: f32, p: &Palette, c: &Config, st: &State, hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    let Some(me) = groups(st).1.map(|i| &st.items[i]) else {
        cv.text("Пока нет ни одной мини-группы", x + cw / 2.0, 140.0, 14.0, false, p.dim, Align::Center);
        for r in buttons(w, 180.0, 1) {
            button(cv, r, "+ Группа", ACCENT, WHITE);
        }
        return;
    };
    let look = me.look;
    cv.card((x, 64.0, cw, 42.0), p);
    for (next, label, bx) in [(false, "‹", x + 8.0), (true, "›", x + cw - 48.0)] {
        button(cv, (bx, 70.0, 40.0, 30.0), label, if hover == Some(Hit::Pick(next)) { p.over } else { p.seg }, p.main);
    }
    let title = cv.fit(&me.title(), 14.0, true, cw - 130.0);
    cv.text(&title, x + cw / 2.0, 85.0, 14.0, true, p.main, Align::Center);

    caption(cv, w, p, 118.0, "ОТКРЫВАТЬ");
    cv.card((x, 124.0, cw, 36.0), p);
    segmented(cv, w, p, 127.0, &["Нажатием", "Наведением"], look.hover as usize, hover, |i| Hit::Open(i == 1));
    caption(cv, w, p, 172.0, "ПОЯВЛЕНИЕ");
    cv.card((x, 178.0, cw, 36.0), p);
    segmented(cv, w, p, 181.0, &group_ui::ANIMATIONS, look.anim as usize, hover, Hit::MenuAnim);
    caption(cv, w, p, 226.0, "СТИЛЬ");
    cv.card((x, 232.0, cw, 36.0), p);
    segmented(cv, w, p, 235.0, &group_ui::STYLES, me.style.min(4), hover, Hit::Style);

    let own_style = me.style == group_ui::OWN;
    if !own_style {
        cv.card((x, 278.0, cw, 106.0), p);
        cv.text("У готовых стилей цвета постоянные", x + cw / 2.0, 318.0, 13.5, true, p.main, Align::Center);
        cv.text("Выберите стиль «Свой», чтобы настроить свои цвета", x + cw / 2.0, 344.0, 12.5, false, p.dim, Align::Center);
    }
    for (accent, name, value) in [(false, "ЦВЕТ ФОНА", look.bg), (true, "ЦВЕТ АКЦЕНТА", look.accent)] {
        if !own_style {
            break;
        }
        caption(cv, w, p, if accent { 340.0 } else { 284.0 }, name);
        let own = value.filter(|v| !PRESETS.contains(v));
        for i in 0..PRESETS.len() + 2 {
            let (sx, sy, sw, sh) = swatch(w, accent, i);
            let (cx, cy) = (sx + sw / 2.0, sy + sh / 2.0);
            let last = i == PRESETS.len() + 1;
            let colour = match i {
                0 => None,
                _ if last => own,
                _ => Some(PRESETS[i - 1]),
            };
            let on = if i == 0 { value.is_none() } else if last { own.is_some() } else { value == colour };
            if on || hover == Some(Hit::Swatch(accent, i)) {
                cv.rect((sx - 3.0, sy - 3.0, sw + 6.0, sh + 6.0), 17.0, if on { ACCENT } else { p.over });
            }
            let face = colour.unwrap_or(p.seg);
            cv.rect((sx - 1.0, sy - 1.0, sw + 2.0, sh + 2.0), 15.0, p.dim);
            cv.rect((sx, sy, sw, sh), 14.0, face);
            if i == 0 {
                cv.text("А", cx, cy, 13.0, true, p.main, Align::Center);
            } else if last && own.is_none() {
                cv.text("+", cx, cy, 16.0, true, p.main, Align::Center);
            }
        }
    }

    cv.card((x, 392.0, cw, 68.0), p);
    for alpha in [false, true] {
        let (tx, ty, len) = look_track(w, alpha);
        let (min, max) = look_range(alpha);
        let set = if alpha { look.opacity } else { look.round };
        let v = set.map_or(if alpha { 100.0 } else { c.round }, |v| v as f32);
        let k = ((v - min) / (max - min)).clamp(0.0, 1.0);
        cv.text(if alpha { "Непрозрачность" } else { "Скругление углов" }, x + 20.0, ty, 13.5, false, p.main, Align::Left);
        cv.rect((tx, ty - 3.0, len, 6.0), 3.0, p.seg);
        cv.rect((tx, ty - 3.0, len * k, 6.0), 3.0, ACCENT);
        cv.dot(tx + len * k, ty + 1.0, 10.0, [0, 0, 0, 55]);
        cv.rect((tx + len * k - 9.0, ty - 9.0, 18.0, 18.0), 9.0, WHITE);
        cv.dot(tx + len * k, ty, 3.5, [ACCENT[0], ACCENT[1], ACCENT[2], 255]);
        let label = if set.is_none() && !alpha { "авто".into() } else { format!("{v:.0}%") };
        cv.text(&label, x + cw - 20.0, ty, 12.5, true, p.dim, Align::Right);
    }

    // живой пример меню
    let mut cells: Vec<group_ui::Cell> = me
        .children
        .iter()
        .take(4)
        .map(|i| group_ui::Cell {
            picture: group_ui::Picture::Glyph(i.glyph().unwrap_or_else(|| default_glyph(i))),
            label: i.title(),
        })
        .collect();
    if cells.is_empty() {
        cells = [("Первый", 3), ("Второй", 5), ("Третий", 9)]
            .map(|(l, g)| group_ui::Cell { picture: group_ui::Picture::Glyph(g), label: l.into() })
            .into();
    }
    let full = group_ui::width(cells.len()) + group_ui::PAD * 2.0;
    let k = (cw / full).min(1.0);
    let lead = group_ui::Picture::Glyph(me.glyph().unwrap_or(23));
    let pm = group_ui::render(cv.s * k, c.round / 100.0, me.style, cv.fonts, &lead, &cells, (1.0, 1.0), 1.0, false, None, (false, false), &look);
    let left = ((x + (cw - full * k) / 2.0) * cv.s) as i32;
    cv.pm.draw_pixmap(left, (468.0 * cv.s) as i32, pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);

    for (hit, label, r) in [(Hit::ApplyAll, "Применить ко всем"), (Hit::ResetLook, "Сбросить")]
        .into_iter()
        .zip(buttons(w, 624.0, 2))
        .map(|((h, l), r)| (h, l, r))
    {
        button(cv, r, label, if hover == Some(hit) { p.over } else { p.card }, p.main);
    }
}

fn behaviour_tab(cv: &mut Canvas, w: f32, p: &Palette, c: &Config, hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    caption(cv, w, p, 62.0, "ГЛАВНОЕ: КОГДА ПРЯТАТЬ ПАНЕЛЬ");
    cv.card((x, 76.0, cw, 50.0), p);
    segmented(cv, w, p, 86.0, &["Никогда", "Полный экран", "Любое окно"], c.hide.min(2), hover, Hit::Hide);
    let lines: &[&str] = match c.hide {
        0 => &["Панель всегда поверх всех окон."],
        1 => &["Панель исчезает, когда игра или видео", "открыты на весь экран."],
        _ => &["Если любое окно хоть чуть-чуть залезает на панель, она", "прячется. Подведите курсор к её месту — и она появится", "(кроме полного экрана)."],
    };
    for (i, line) in lines.iter().enumerate() {
        cv.text(line, x + 4.0, 152.0 + i as f32 * 22.0, 12.5, false, p.dim, Align::Left);
    }
    caption(cv, w, p, 240.0, "ЗНАЧОК В ТРЕЕ");
    cv.card((x, 254.0, cw, 78.0), p);
    cv.text("Возле часов: левый клик — спрятать или показать панель,", x + 16.0, 280.0, 12.5, false, p.main, Align::Left);
    cv.text("правый — настройки, обновления и «Закрыть».", x + 16.0, 304.0, 12.5, false, p.main, Align::Left);
    caption(cv, w, p, 358.0, "УВЕДОМЛЕНИЯ И НОВОСТИ");
    cv.card((x, 372.0, cw, 92.0), p);
    for (hit, label, on, y) in [(Hit::Notify, "Показывать уведомления возле панели", c.notify, 396.0), (Hit::News, "Скидки Steam и новости при запуске", c.news, 440.0)] {
        cv.text(label, x + 16.0, y, 13.5, false, if hover == Some(hit) { ACCENT } else { p.main }, Align::Left);
        let sx = x + cw - 58.0;
        cv.rect((sx, y - 11.0, 42.0, 22.0), 11.0, if on { ACCENT } else { p.line });
        cv.dot(sx + if on { 31.0 } else { 11.0 }, y, 8.5, [255, 255, 255, 255]);
    }
}

fn look_tab(cv: &mut Canvas, w: f32, p: &Palette, c: &Config, hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    for (title, y) in [("ТЕМА", 62.0), ("СТИЛЬ ПАНЕЛИ", 142.0), ("АНИМАЦИЯ ОТКРЫТИЯ", 224.0)] {
        caption(cv, w, p, y, title);
    }
    for r in [(x, 76.0, cw, 50.0), (x, 156.0, cw, 50.0), (x, 238.0, cw, 128.0), (x, 404.0, cw, 210.0)] {
        cv.card(r, p);
    }
    let theme = THEMES.iter().position(|t| *t == c.theme).unwrap_or(2);
    let anim = ANIMS.iter().position(|a| *a == c.anim).unwrap_or(0);
    caption(cv, w, p, 390.0, "ПАНЕЛЬ");
    segmented(cv, w, p, 86.0, &["Тёмная", "Светлая", "Как в системе"], theme, hover, Hit::Theme);
    segmented(cv, w, p, 166.0, &["Капсула", "У края экрана"], c.dock as usize, hover, Hit::Dock);
    segmented(cv, w, p, 248.0, &["Плавная", "Пружина", "Каскад", "Нет"], anim, hover, Hit::Anim);
    segmented(cv, w, p, 284.0, &["Отскок", "Желе", "Сбоку"], anim.checked_sub(4).unwrap_or(9), hover, |i| Hit::Anim(i + 4));

    for sl in crate::config::LOOK {
        slider(cv, w, p, c, sl, hover);
    }

    cv.text("Изменения применяются сразу", x + cw / 2.0, 662.0, 12.0, false, p.dim, Align::Center);
}

fn button(cv: &mut Canvas, r: R, label: &str, fill_color: [u8; 3], text: [u8; 3]) {
    cv.rect(r, 10.0, fill_color);
    let label = cv.fit(label, 12.5, true, r.2 - 8.0);
    cv.text(&label, r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, 12.5, true, text, Align::Center);
}

/// Значок пункта в квадрате с центром (cx, cy).
fn item_icon(cv: &mut Canvas, item: &Item, image: Option<&Pixmap>, cx: f32, cy: f32, color: [u8; 3]) {
    if let Some(g) = item.glyph() {
        cv.line_icon(g, cx, cy, 20.0, color);
    } else if let Some(img) = image {
        let k = 22.0 * cv.s / img.width().max(img.height()) as f32;
        let tr = Transform::from_row(k, 0.0, 0.0, k, (cx - 11.0) * cv.s, (cy - 11.0) * cv.s);
        let pp = PixmapPaint { quality: FilterQuality::Bicubic, ..PixmapPaint::default() };
        cv.pm.draw_pixmap(0, 0, img.as_ref(), &pp, tr, None);
    } else if let Some(n) = item.builtin() {
        // тот же значок, что и на панели, в цвете текста
        let mut ic = crate::draw::icon(n, 20.0 / 28.0 * cv.s);
        for px in ic.data_mut().chunks_exact_mut(4) {
            for k in 0..3 {
                px[k] = (color[k] as u32 * px[3] as u32 / 255) as u8;
            }
        }
        let (x, y) = (cx * cv.s - ic.width() as f32 / 2.0, cy * cv.s - ic.height() as f32 / 2.0);
        cv.pm.draw_pixmap(x.round() as i32, y.round() as i32, ic.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    } else {
        cv.line_icon(default_glyph(item), cx, cy, 20.0, color);
    }
}

/// Значок из набора, когда своего нет.
pub fn default_glyph(item: &Item) -> usize {
    match (item.builtin(), item.kind) {
        (Some(1), _) => 23,
        (Some(2), _) => 3,
        (Some(3), _) | (_, Kind::Folder) => 10,
        (Some(4), _) => 20,
        (_, Kind::Link) => 11,
        (_, Kind::Group) => 23,
        (_, Kind::Action) => ACTIONS.iter().find(|a| a.0 == item.path).map_or(21, |a| a.2),
        _ => 22,
    }
}

fn list_view(cv: &mut Canvas, w: f32, p: &Palette, c: &Config, st: &State, images: &[Option<Pixmap>], hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    let (items, group) = list(st);
    let (top, visible) = list_area(st.view);
    let field = |addr: Addr, item: &Item| match st.editing {
        Some((a, text)) if a == addr => (format!("{text}|"), true),
        _ => (item.title(), false),
    };

    if let View::Group(g) = st.view {
        let Some(me) = st.items.get(g) else { return };
        button(cv, (x, 52.0, 90.0, 30.0), "‹ Назад", if hover == Some(Hit::Back) { p.over } else { p.card }, p.main);
        cv.text("Мини-группа", x + cw, 67.0, 13.0, false, p.dim, Align::Right);
        cv.card((x, 90.0, cw, 50.0), p);
        cv.rect((x + 10.0, 95.0, 40.0, 40.0), 20.0, ACCENT);
        let lead = me.glyph().unwrap_or(23);
        match images.last().and_then(|i| i.as_ref()) {
            Some(img) if me.glyph().is_none() && !me.icon.is_empty() => item_icon(cv, me, Some(img), x + 30.0, 115.0, WHITE),
            _ => cv.line_icon(lead, x + 30.0, 115.0, 22.0, WHITE),
        }
        let (name, editing) = field((None, g), me);
        if editing {
            cv.rect((x + 58.0, 98.0, cw - 190.0, 34.0), 8.0, p.seg);
        }
        let name = cv.fit(&name, 15.0, true, cw - 210.0);
        cv.text(&name, x + 68.0, 115.0, 15.0, true, p.main, Align::Left);
        cv.text("имя и значок — клик", x + cw - 14.0, 115.0, 11.0, false, p.dim, Align::Right);

        caption(cv, w, p, 164.0, "ЦВЕТ МЕНЮ");
        cv.card((x, 178.0, cw, 50.0), p);
        segmented(cv, w, p, 188.0, &STYLES, me.style, hover, Hit::Style);
        if !me.path.is_empty() {
            source_card(cv, w, p, hover);
            return;
        }
        caption(cv, w, p, 258.0, "ПУНКТЫ — ПЕРЕТАСКИВАЙТЕ, ЧТОБЫ МЕНЯТЬ ПОРЯДОК");
        cv.text(&format!("{} из {MAX_GROUP}", items.len()), x + cw - 4.0, 258.0, 11.0, false, p.dim, Align::Right);
    } else {
        caption(cv, w, p, 62.0, "КНОПКИ ПАНЕЛИ — ПЕРЕТАСКИВАЙТЕ ДЛЯ ПОРЯДКА");
        cv.text(&format!("{} из {MAX_ITEMS}", items.len()), x + cw - 4.0, 62.0, 11.0, false, p.dim, Align::Right);
    }

    cv.card((x, top - 6.0, cw, visible as f32 * ROW + 12.0), p);
    if items.is_empty() {
        cv.text("Пока пусто — добавьте что-нибудь кнопками ниже", x + cw / 2.0, top + 70.0, 13.0, false, p.dim, Align::Center);
    }
    for (row, (i, item)) in items.iter().enumerate().skip(st.scroll).take(visible).enumerate() {
        let y = top + row as f32 * ROW;
        let dragged = st.drag.is_some_and(|d| d.0 == i);
        if dragged || hover == Some(Hit::Row(i)) {
            cv.rect((x + 4.0, y + 1.0, cw - 8.0, ROW - 2.0), 9.0, p.over);
        }
        // «ручка» перетаскивания
        for k in 0..6 {
            let (dx, dy) = ((k % 2) as f32 * 5.0, (k / 2) as f32 * 5.0);
            cv.dot(x + 14.0 + dx, y + 14.0 + dy, 1.4, [p.dim[0], p.dim[1], p.dim[2], 255]);
        }
        let over_icon = hover == Some(Hit::Icon((group, i)));
        cv.rect((x + 30.0, y + 3.0, 32.0, 32.0), 9.0, if over_icon { ACCENT } else { p.seg });
        item_icon(cv, item, images.get(i).and_then(|x| x.as_ref()), x + 46.0, y + 19.0, if over_icon { WHITE } else { p.main });

        let (name, editing) = field((group, i), item);
        if editing {
            cv.rect((x + 68.0, y + 3.0, cw - 210.0, 32.0), 8.0, p.seg);
        }
        let name = cv.fit(&name, 13.5, false, cw - 230.0);
        cv.text(&name, x + 76.0, y + ROW / 2.0, 13.5, false, p.main, Align::Left);
        if item.kind == Kind::Group {
            let on = hover == Some(Hit::Edit(i));
            button(cv, (x + cw - 134.0, y + 5.0, 84.0, 28.0), "Настроить", if on { ACCENT } else { p.seg }, if on { WHITE } else { p.main });
        }
        let del = hover == Some(Hit::Remove(i));
        cv.rect((x + cw - 42.0, y + 5.0, 30.0, 28.0), 8.0, if del { RED } else { p.seg });
        cv.text("×", x + cw - 27.0, y + 18.0, 16.0, false, if del { WHITE } else { p.main }, Align::Center);
    }
    if let Some((_, to)) = st.drag {
        let row = to.saturating_sub(st.scroll);
        cv.rect((x + 10.0, top + row as f32 * ROW - 1.0, cw - 20.0, 3.0), 1.5, ACCENT);
    }
    if items.len() > visible {
        let track = visible as f32 * ROW;
        let size = track * visible as f32 / items.len() as f32;
        let pos = (track - size) * st.scroll as f32 / (items.len() - visible) as f32;
        cv.rect((x + cw - 6.0, top + pos, 3.0, size), 1.5, p.line);
    }

    let add = |cv: &mut Canvas, hit: Hit, r: R, label: &str| {
        let main = hit == Hit::NewGroup;
        let on = hover == Some(hit);
        let color = if main { if on { [130, 122, 245] } else { ACCENT } } else if on { p.over } else { p.card };
        button(cv, r, label, color, if main { WHITE } else { p.main });
    };
    if let View::Group(_) = st.view {
        if items.len() < MAX_GROUP {
            let labels = [(Hit::AddFile, "+ Программа"), (Hit::AddFolder, "+ Папка"), (Hit::AddLink, "+ Ссылка"), (Hit::AddBuiltin, "+ Готовое")];
            for ((hit, label), r) in labels.into_iter().zip(buttons(w, 482.0, 4)) {
                add(cv, hit, r, label);
            }
        }
        cv.text("Ссылка берётся из буфера обмена: сначала скопируйте адрес", x + cw / 2.0, 544.0, 11.5, false, p.dim, Align::Center);
    } else {
        if items.len() < MAX_ITEMS {
            let labels = [(Hit::NewGroup, "+ Группа"), (Hit::AddFile, "+ Файл"), (Hit::AddFolder, "+ Папка"), (Hit::AddLink, "+ Ссылка"), (Hit::AddBuiltin, "+ Готовое")];
            for ((hit, label), r) in labels.into_iter().zip(buttons(w, 450.0, 5)) {
                add(cv, hit, r, label);
            }
        }
        caption(cv, w, p, 504.0, "КАК ОТКРЫВАТЬ ПАПКИ");
        cv.card((x, 512.0, cw, 50.0), p);
        segmented(cv, w, p, 522.0, &["В проводнике", "В приложении"], c.in_app as usize, hover, Hit::Mode);
    }
}

/// Редактор группы Steam: список заполняется сам.
fn source_card(cv: &mut Canvas, w: f32, p: &Palette, hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    caption(cv, w, p, 258.0, "ИГРЫ STEAM");
    cv.card((x, 272.0, cw, 100.0), p);
    let lines = ["Установленные игры берутся из Steam сами.", "Колесо мыши листает список,", "правый клик по игре — скрыть или поднять в начало."];
    for (i, line) in lines.iter().enumerate() {
        cv.text(line, x + 16.0, 294.0 + i as f32 * 22.0, 12.5, false, p.main, Align::Left);
    }
    for r in buttons(w, 560.0, 1) {
        button(cv, r, "Вернуть скрытые", if hover == Some(Hit::Unhide) { p.over } else { p.card }, p.main);
    }
}

fn picker(cv: &mut Canvas, w: f32, p: &Palette, scroll: usize, hover: Option<Hit>) {
    let (x, cw) = content_x(w);
    button(cv, (x, 56.0, 90.0, 30.0), "‹ Назад", if hover == Some(Hit::Back) { p.over } else { p.card }, p.main);
    cv.text("Выберите значок", x + cw, 71.0, 13.0, false, p.dim, Align::Right);
    cv.card((x, 118.0, cw, 284.0), p);
    let first = scroll * PICK_COLS;
    for i in first..glyphs::count().min(first + PICK_COLS * PICK_ROWS) {
        let r = glyph_cell(w, i - first);
        let on = hover == Some(Hit::Glyph(i));
        cv.rect(r, 12.0, if on { ACCENT } else { p.seg });
        cv.line_icon(i, r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, 28.0, if on { WHITE } else { p.main });
    }
    let labels = [(Hit::IconFile, "Свой значок из файла…"), (Hit::IconDefault, "По умолчанию")];
    for ((hit, label), r) in labels.into_iter().zip(buttons(w, 420.0, 2)) {
        button(cv, r, label, if hover == Some(hit) { p.over } else { p.card }, p.main);
    }
    let (x, cw) = content_x(w);
    cv.text("Колесо мыши — ещё значки", x + cw / 2.0, 478.0, 12.0, false, p.dim, Align::Center);
}
