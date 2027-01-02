//! Отрисовка панели. Всё в «логических» пикселях, `s` — масштаб экрана.
use crate::config::Anim;
use crate::glass::{self, Glass};
use tiny_skia::*;

pub const PAD: f32 = 22.0; // поле под тень и изгибы у края
pub const W: f32 = 64.0;
pub const H_CLOSED: f32 = 64.0;
pub const MAX: usize = 1 + crate::items::MAX_ITEMS;
const LINE: usize = 100; // значки из набора идут после встроенных
pub const BTN_R: f32 = 28.0;

/// `step` — расстояние между центрами кнопок.
pub fn center(i: usize, step: f32) -> (f32, f32) {
    let (tall, pinned) = LAYOUT.get();
    let top = PAD + H_CLOSED / 2.0;
    if tall <= 0.0 {
        return (PAD + W / 2.0, top + step * i as f32);
    }
    let bit = 1u64 << i.min(63);
    let before = (pinned & (bit - 1)).count_ones() as usize;
    let y = if pinned & bit != 0 {
        // прижатые стоят у нижнего конца в том же порядке
        let after = pinned.count_ones() as usize - before - 1;
        PAD + tall - H_CLOSED / 2.0 - GRIP - step * after as f32
    } else {
        top + step * (i - before) as f32
    };
    (PAD + W / 2.0, y)
}

pub const GRIP: f32 = 10.0; // место под «ручку» на нижнем конце высокой панели

thread_local! {
    /// (высота панели «во всю высоту» или 0, какие кнопки прижаты вниз — по битам)
    static LAYOUT: std::cell::Cell<(f32, u64)> = const { std::cell::Cell::new((0.0, 0)) };
}

/// Задаёт раскладку высокой панели; `tall = 0` — обычная.
pub fn layout(tall: f32, pinned: u64) {
    LAYOUT.set((tall, pinned));
}

/// Высота, которой хватает всем кнопкам.
pub fn content(n: usize, step: f32) -> f32 {
    H_CLOSED + step * (n - 1) as f32
}

pub fn h_open(n: usize, step: f32) -> f32 {
    let tall = LAYOUT.get().0;
    if tall <= 0.0 {
        content(n, step)
    } else {
        tall.max(content(n, step) + GRIP * 2.0)
    }
}

const EXTRA: f32 = 30.0; // запас снизу под «пружину»

fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

fn ease_back(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * x.powi(3) + 1.4 * x.powi(2)
}

fn ease_bounce(x: f32) -> f32 {
    let (n, d) = (7.5625, 2.75);
    let x = x.clamp(0.0, 1.0);
    if x < 1.0 / d {
        n * x * x
    } else if x < 2.0 / d {
        let x = x - 1.5 / d;
        n * x * x + 0.75
    } else if x < 2.5 / d {
        let x = x - 2.25 / d;
        n * x * x + 0.9375
    } else {
        let x = x - 2.625 / d;
        n * x * x + 0.984375
    }
}

fn ease_elastic(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x >= 1.0 {
        return 1.0;
    }
    1.0 - (-7.0 * x).exp() * (x * 14.0).cos()
}

/// Высота панели при прогрессе раскрытия t (0..1).
pub fn height(t: f32, anim: Anim, spin: bool, n: usize, step: f32) -> f32 {
    // если звезда крутится, панель начинает расти чуть позже
    let t = if spin { ((t - 0.18) / 0.82).clamp(0.0, 1.0) } else { t };
    let e = match anim {
        Anim::Smooth => ease_out(t),
        Anim::Spring => ease_back(t),
        Anim::Cascade => ease_out(t / 0.45),
        Anim::Off => t,
        Anim::Bounce => ease_bounce(t),
        Anim::Elastic => ease_elastic(t),
        Anim::Side => ease_out(t / 0.5),
    };
    // перелёт не должен выходить за окно
    (H_CLOSED + (h_open(n, step) - H_CLOSED) * e).min(h_open(n, step) + EXTRA - 6.0)
}

/// Какая кнопка под точкой (логические координаты окна).
pub fn hit(x: f32, y: f32, open: bool, count: usize, step: f32) -> Option<usize> {
    let n = if open { count } else { 1 };
    (0..n).find(|&i| {
        let (cx, cy) = center(i, step);
        (x - cx).powi(2) + (y - cy).powi(2) <= BTN_R * BTN_R
    })
}

pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * 0.5523;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    p.close();
    p.finish().unwrap()
}

pub fn solid(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, a);
    p.anti_alias = true;
    p
}

pub fn vgrad(y0: f32, y1: f32, stops: &[(f32, [u8; 4])]) -> Paint<'static> {
    let stops = stops
        .iter()
        .map(|&(at, c)| GradientStop::new(at, Color::from_rgba8(c[0], c[1], c[2], c[3])))
        .collect();
    let mut p = Paint::default();
    p.anti_alias = true;
    p.shader = LinearGradient::new(
        Point::from_xy(0.0, y0),
        Point::from_xy(0.0, y1.max(y0 + 1.0)),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    p
}

pub fn fill(pm: &mut Pixmap, path: &Path, paint: &Paint, ts: Transform) {
    pm.fill_path(path, paint, FillRule::Winding, ts, None);
}

pub fn stroke(pm: &mut Pixmap, path: &Path, paint: &Paint, width: f32, ts: Transform) {
    let st = Stroke { width, ..Stroke::default() };
    pm.stroke_path(path, paint, &st, ts, None);
}

pub fn circle(x: f32, y: f32, r: f32) -> Path {
    PathBuilder::from_circle(x, y, r).unwrap()
}

/// Значок в квадрате 28x28 с центром в (14, 14).
pub fn icon(i: usize, s: f32) -> Pixmap {
    let side = (28.0 * s).ceil() as u32;
    if i >= LINE {
        return crate::glyphs::line_icon(i - LINE, side, [255, 255, 255]);
    }
    let mut pm = Pixmap::new(side, side).unwrap();
    let ts = Transform::from_scale(s, s);
    let white = solid(255, 255, 255, 255);

    match i {
        0 => {
            // искра
            let mut p = PathBuilder::new();
            p.move_to(14.0, 2.0);
            p.quad_to(17.0, 11.0, 26.0, 14.0);
            p.quad_to(17.0, 17.0, 14.0, 26.0);
            p.quad_to(11.0, 17.0, 2.0, 14.0);
            p.quad_to(11.0, 11.0, 14.0, 2.0);
            p.close();
            fill(&mut pm, &p.finish().unwrap(), &white, ts);
        }
        // остальные — контуром той же толщины, что и значки из набора
        2 => return crate::glyphs::line_icon(3, side, [255, 255, 255]),
        3 => return crate::glyphs::line_icon(10, side, [255, 255, 255]),
        5 => return crate::glyphs::line_icon(22, side, [255, 255, 255]),
        _ => {
            let pen = Stroke { width: 2.2, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
            let mut p = PathBuilder::new();
            let mut dots = PathBuilder::new();
            if i == 1 {
                // календарь
                p.push_path(&rrect(4.5, 5.5, 19.0, 18.0, 4.0));
                p.move_to(4.5, 11.5);
                p.line_to(23.5, 11.5);
                for x in [10.0, 18.0] {
                    p.move_to(x, 3.0);
                    p.line_to(x, 7.5);
                }
                for x in [9.5, 14.0, 18.5] {
                    dots.push_circle(x, 17.5, 1.5);
                }
            } else {
                // график
                p.push_path(&rrect(4.0, 4.0, 20.0, 20.0, 5.0));
                for (x, y) in [(9.5, 15.0), (14.0, 10.0), (18.5, 17.0)] {
                    p.move_to(x, y);
                    p.line_to(x, 19.0);
                }
            }
            pm.stroke_path(&p.finish().unwrap(), &white, &pen, ts, None);
            if let Some(d) = dots.finish() {
                pm.fill_path(&d, &white, FillRule::Winding, ts, None);
            }
        }
    }
    pm
}

pub fn size(s: f32, n: usize, step: f32) -> (u32, u32) {
    (((W + PAD * 2.0) * s).ceil() as u32, ((h_open(n, step) + PAD * 2.0 + EXTRA) * s).ceil() as u32)
}

/// Что нарисовано на кнопке: встроенный значок или картинка пользователя.
#[derive(Clone, Copy)]
pub enum Face<'a> {
    Glyph(usize),
    Line(usize), // значок из набора
    Image(&'a Pixmap),
}

fn scaled(src: &Pixmap, s: f32) -> Pixmap {
    let side = (28.0 * s).ceil().max(1.0) as u32;
    let mut pm = Pixmap::new(side, side).unwrap();
    let k = side as f32 / src.width().max(src.height()) as f32;
    let tr = Transform::from_row(
        k, 0.0, 0.0, k,
        (side as f32 - src.width() as f32 * k) / 2.0,
        (side as f32 - src.height() as f32 * k) / 2.0,
    );
    let pp = PixmapPaint { quality: FilterQuality::Bicubic, ..PixmapPaint::default() };
    pm.draw_pixmap(0, 0, src.as_ref(), &pp, tr, None);
    pm
}

/// Форма пристыкованной панели: плоская сторона у края экрана и два изгиба.
fn docked(h: f32, r: f32, left: bool) -> Path {
    let flare = PAD;
    // строим для правого края, для левого отражаем по горизонтали
    let (x0, x1, top, bot) = (PAD, PAD + W, PAD, PAD + h);
    let r = r.min(h / 2.0).min(W - flare);
    let k = r * 0.5523;
    let mut p = PathBuilder::new();
    p.move_to(x1, top - flare);
    p.quad_to(x1, top, x1 - flare, top);
    p.line_to(x0 + r, top);
    p.cubic_to(x0 + r - k, top, x0, top + r - k, x0, top + r);
    p.line_to(x0, bot - r);
    p.cubic_to(x0, bot - r + k, x0 + r - k, bot, x0 + r, bot);
    p.line_to(x1 - flare, bot);
    p.quad_to(x1, bot, x1, bot + flare);
    p.close();
    let path = p.finish().unwrap();
    if left {
        path.transform(Transform::from_row(-1.0, 0.0, 0.0, 1.0, W + PAD * 2.0, 0.0)).unwrap()
    } else {
        path
    }
}

/// Квадрат с центром в точке, скруглённый на долю `k` (1 — круг).
fn tile(cx: f32, cy: f32, r: f32, k: f32) -> Path {
    rrect(cx - r, cy - r, r * 2.0, r * 2.0, (r * k).max(0.5))
}

fn tint(pm: &mut Pixmap, c: [u8; 3]) {
    for px in pm.data_mut().chunks_exact_mut(4) {
        for k in 0..3 {
            px[k] = (c[k] as u32 * px[3] as u32 / 255) as u8;
        }
    }
}

const RINGS: [[u8; 3]; 4] = [[255, 122, 80], [70, 205, 180], [235, 205, 70], [130, 122, 245]];

/// «Капля», которая тянется за курсором (логические координаты).
#[derive(Clone, Copy, Default)]
pub struct Drop {
    pub x: f32,
    pub y: f32,
    pub stretch: f32,
    pub alpha: f32,
}

pub struct Frame<'a> {
    pub glass: Option<(Glass, &'a Pixmap)>,
    pub drop: Option<Drop>,
    pub round: f32,         // 0..1
    pub dock: Option<bool>, // панель у края: true — левого
    pub faces: &'a [Face<'a>],
    pub t: f32,
    pub anim: Anim,
    pub dark: bool,
    pub star_anim: usize,
    pub star_idle: usize,
    pub badge: bool, // есть непрочитанное
    pub phase: f32, // секунды, для анимации в покое
    pub zoom: f32,    // насколько растёт значок под курсором (0.14 = на 14%)
    pub step: f32,    // расстояние между кнопками
    pub opacity: f32, // 0..1
    pub hover: [f32; MAX], // 0..1, плавная подсветка каждой кнопки
    pub pressed: Option<usize>,
}

pub fn render(s: f32, f: &Frame) -> Pixmap {
    let n = f.faces.len().clamp(1, MAX);
    let (pw, ph) = size(s, n, f.step);
    let mut pm = Pixmap::new(pw, ph).unwrap();
    let ts = Transform::from_scale(s, s);
    let h = height(f.t, f.anim, f.star_anim != 0, n, f.step);

    let radius = W / 2.0 * f.round;
    let body = match f.dock {
        Some(left) => docked(h, radius, left),
        None => rrect(PAD, PAD, W, h, radius.max(0.5)),
    };
    // мягкая тень: несколько полупрозрачных обводок
    for n in (1..=8).rev() {
        stroke(&mut pm, &body, &solid(10, 8, 30, 3), n as f32 * 2.0, Transform::from_translate(0.0, 2.0).post_scale(s, s));
    }
    let mut clear = solid(0, 0, 0, 0);
    clear.blend_mode = BlendMode::Source;
    fill(&mut pm, &body, &clear, ts);
    let body_px = body.clone().transform(ts).unwrap();

    if let Some((g, back)) = f.glass {
        glass::paint(&mut pm, &body_px, back, g, s);
        if let Some(left) = f.dock {
            let x = if left { 0.0 } else { PAD + W };
            if let Some(out) = Rect::from_xywh(x * s, 0.0, PAD * s, ph as f32) {
                pm.fill_rect(out, &clear, Transform::identity(), None);
            }
        }
    } else if let Some(left) = f.dock {
        let color = if f.dark { solid(9, 9, 12, 255) } else { solid(250, 249, 252, 255) };
        fill(&mut pm, &body, &color, ts);
        // за краем экрана (там может быть другой монитор) ничего не рисуем
        let x = if left { 0.0 } else { PAD + W };
        if let Some(out) = Rect::from_xywh(x * s, 0.0, PAD * s, ph as f32) {
            pm.fill_rect(out, &clear, Transform::identity(), None);
        }
    } else {
        let stops: &[(f32, [u8; 4])] = if f.dark {
            &[(0.0, [44, 42, 52, 244]), (1.0, [22, 21, 30, 244])]
        } else {
            &[(0.0, [138, 134, 184, 232]), (0.45, [96, 92, 156, 232]), (1.0, [52, 46, 100, 238])]
        };
        // градиент задан в пикселях окна, поэтому путь масштабируем заранее
        fill(&mut pm, &body_px, &vgrad(PAD * s, (PAD + h) * s, stops), Transform::identity());
        let rim_stops: &[(f32, [u8; 4])] = if f.dark {
            &[(0.0, [255, 255, 255, 40]), (1.0, [255, 255, 255, 14])]
        } else {
            &[(0.0, [255, 255, 255, 120]), (1.0, [255, 255, 255, 40])]
        };
        let edge = rrect(PAD + 0.75, PAD + 0.75, W - 1.5, h - 1.5, radius.max(0.5)).transform(ts).unwrap();
        stroke(&mut pm, &edge, &vgrad(PAD * s, (PAD + h) * s, rim_stops), 1.0 * s, Transform::identity());
    }
    // ручка на конце высокой панели: за неё тянут, чтобы изменить высоту
    if LAYOUT.get().0 > 0.0 && f.t >= 1.0 {
        let c = if f.dock.is_some() && !f.dark && f.glass.is_none() { solid(60, 55, 80, 90) } else { solid(255, 255, 255, 90) };
        fill(&mut pm, &rrect(PAD + W / 2.0 - 11.0, PAD + h - 7.0, 22.0, 3.0, 1.5), &c, ts);
    }
    // цвет значков на однотонной панели у края
    let flat = f.dock.is_some() || f.glass.is_some();
    let ink: Option<[u8; 3]> = flat.then(|| if f.dark { [242, 240, 245] } else { [38, 34, 48] });
    // внутренний радиус = внешний − отступ
    let gap = W / 2.0 - BTN_R;
    let inner = ((radius - gap) / BTN_R).clamp(0.08, 1.0);

    let drop = f.drop.filter(|d| d.alpha > 0.01 && f.t >= 1.0);
    if let Some(d) = drop {
        // вытягиваясь по высоте, капля сужается — как жидкость
        let (w, h) = (BTN_R * 2.0 - d.stretch * 0.6, BTN_R * 2.0 + d.stretch);
        let r = (w / 2.0 * inner).max(0.5);
        let shape = rrect(d.x - w / 2.0, d.y - h / 2.0, w, h, r);
        let dark_classic = !flat && f.dark;
        let a = if dark_classic { 245.0 } else if f.glass.is_some() { 60.0 } else { 80.0 };
        let c = match ink {
            Some(ink) if f.glass.is_none() => solid(ink[0], ink[1], ink[2], (40.0 * d.alpha) as u8),
            _ => solid(255, 255, 255, (a * d.alpha) as u8),
        };
        fill(&mut pm, &shape, &c, ts);
        if !dark_classic {
            stroke(&mut pm, &shape, &solid(255, 255, 255, (110.0 * d.alpha) as u8), 1.0, ts);
        }
    }

    for i in 0..n {
        let (cx, mut cy) = center(i, f.step);
        let mut alpha = 1.0;
        let mut k = 1.0;
        let mut shift = 0.0;
        if i > 0 {
            // насколько панель уже доросла до кнопки
            alpha = ((PAD + h - cy - 8.0) / 24.0).clamp(0.0, 1.0);
            match f.anim {
                Anim::Cascade => {
                    let start = 0.3 + 0.36 * (i - 1) as f32 / (n.max(3) - 2) as f32;
                    let q = ((f.t - start) / 0.34).clamp(0.0, 1.0);
                    alpha *= ease_out(q);
                    k = 0.3 + 0.7 * ease_back(q);
                }
                Anim::Off => {}
                Anim::Side => {
                    let start = 0.2 + 0.4 * (i - 1) as f32 / (n.max(3) - 2) as f32;
                    let q = ((f.t - start) / 0.38).clamp(0.0, 1.0);
                    alpha *= ease_out(q);
                    shift = (1.0 - ease_back(q)) * if f.dock == Some(true) { -34.0 } else { 34.0 };
                }
                _ => cy -= (1.0 - alpha) * 14.0, // выезжает сверху вниз
            }
        }
        if alpha <= 0.01 {
            continue;
        }
        let hv = f.hover[i];
        let is_down = f.pressed == Some(i);
        // тёмная тема: под курсором белый круг и тёмный значок, как на макете
        let inverted = !flat && f.dark && i > 0 && hv > 0.01;
        if let Some(ink) = ink {
            // как на макете: тёмные «плашки» с цветным кольцом
            let c = tile(cx, cy, BTN_R - 3.0, inner);
            let base = (18.0 + 30.0 * hv) * alpha;
            fill(&mut pm, &c, &solid(ink[0], ink[1], ink[2], base as u8), ts);
            if i > 0 {
                let ring = RINGS[(i - 1) % RINGS.len()];
                stroke(&mut pm, &c, &solid(ring[0], ring[1], ring[2], ((150.0 + 105.0 * hv) * alpha) as u8), 2.2, ts);
            }
        } else if i == 0 {
            let base = if f.dark { 28.0 } else { 50.0 };
            let c = tile(cx, cy, BTN_R, inner);
            fill(&mut pm, &c, &solid(255, 255, 255, (base + 35.0 * hv) as u8), ts);
            stroke(&mut pm, &c, &solid(255, 255, 255, if f.dark { 25 } else { 60 }), 1.0, ts);
        } else if hv > 0.01 && drop.is_none() {
            let r = BTN_R * (0.7 + 0.3 * ease_out(hv));
            let a = if f.dark { 245.0 } else { 80.0 };
            fill(&mut pm, &tile(cx, cy, r, inner), &solid(255, 255, 255, (a * hv * alpha) as u8), ts);
        }
        k *= 1.0 + f.zoom * ease_out(hv);
        if is_down {
            k *= 0.88;
        }
        // пока значок движется или растёт, рисуем его вдвое крупнее и плавно уменьшаем:
        // иначе он прыгает по целым пикселям
        let moving = (k - 1.0).abs() > 0.001 || (f.t > 0.0 && f.t < 1.0) || (i == 0 && f.star_idle > 0);
        let fine = if moving { s * 2.0 } else { s };
        let (mut ic, glyph) = match f.faces[i] {
            Face::Glyph(g) => (icon(g, fine), true),
            Face::Line(n) => (icon(LINE + n, fine), true),
            Face::Image(img) => (scaled(img, fine), false),
        };
        let mut opacity = alpha;
        if let Some(ink) = ink {
            if glyph {
                tint(&mut ic, ink);
            }
        } else if glyph && inverted && hv > 0.5 {
            tint(&mut ic, [30, 24, 34]);
        } else if glyph && f.dark && i > 0 {
            opacity *= 0.82;
        }

        let pp = PixmapPaint { opacity, quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
        let mut tr = if moving {
            let q = k.max(0.05) * s / fine;
            let (w, h) = (ic.width() as f32 / 2.0, ic.height() as f32 / 2.0);
            Transform::from_row(q, 0.0, 0.0, q, (cx + shift) * s - w * q, cy * s - h * q)
        } else {
            let x = (cx + shift) * s - ic.width() as f32 / 2.0;
            let y = cy * s - ic.height() as f32 / 2.0;
            Transform::from_translate(x.round(), y.round())
        };
        let mut pp = pp;
        if i == 0 {
            let (m, fade) = star_motion(f, cx * s, cy * s, s);
            tr = tr.post_concat(m);
            pp.opacity *= fade;
        }
        pm.draw_pixmap(0, 0, ic.as_ref(), &pp, tr, None);
        if i == 0 && f.badge {
            let dot = Transform::from_scale(s, s);
            fill(&mut pm, &circle(cx + 17.0, cy - 17.0, 7.0), &solid(255, 255, 255, 255), dot);
            fill(&mut pm, &circle(cx + 17.0, cy - 17.0, 5.0), &solid(240, 62, 80, 255), dot);
        }
    }
    if f.opacity < 1.0 {
        // цвета уже умножены на альфу, поэтому гасим все четыре канала
        for v in pm.data_mut() {
            *v = (*v as f32 * f.opacity) as u8;
        }
    }
    pm
}

/// Движение звезды: преобразование вокруг её центра и прозрачность.
fn star_motion(f: &Frame, cx: f32, cy: f32, s: f32) -> (Transform, f32) {
    let around = |sx: f32, sy: f32, deg: f32, dy: f32| {
        Transform::from_translate(cx, cy + dy * s)
            .pre_concat(Transform::from_rotate(deg))
            .pre_scale(sx, sy)
            .pre_translate(-cx, -cy)
    };
    let pi = std::f32::consts::PI;
    let q = (f.t / 0.65).clamp(0.0, 1.0);
    let moving = f.anim != Anim::Off && q > 0.0 && q < 1.0;
    if moving && f.star_anim != 0 {
        let wave = (q * pi).sin();
        return (
            match f.star_anim {
                1 => around(1.0, 1.0, 360.0 * q * q * (3.0 - 2.0 * q), 0.0),
                2 => around(1.0 + 0.5 * wave, 1.0 + 0.5 * wave, 0.0, 0.0),
                3 => around(1.0 - 0.15 * wave, 1.0 + 0.15 * wave, 0.0, -13.0 * wave),
                4 => around(1.0, 1.0, 40.0 * (q * pi * 4.0).sin() * (1.0 - q), 0.0),
                _ => around((q * pi * 2.0).cos().abs().max(0.05), 1.0, 0.0, 0.0),
            },
            1.0,
        );
    }
    let t = f.phase;
    match f.star_idle {
        1 => {
            let k = 1.0 + 0.09 * (t * 2.2).sin();
            (around(k, k, 0.0, 0.0), 1.0)
        }
        2 => (around(1.0, 1.0, (t * 36.0) % 360.0, 0.0), 1.0),
        3 => {
            let w = (t * 3.1).sin() * (t * 1.3).sin();
            (around(1.0 + 0.06 * w, 1.0 + 0.06 * w, 8.0 * w, 0.0), 0.72 + 0.28 * w.abs())
        }
        _ => (Transform::identity(), 1.0),
    }
}

#[cfg(test)]
mod tall_tests {
    use super::*;

    #[test]
    fn pinned_buttons_stay_below_the_rest() {
        let (n, step) = (6, 74.0);
        layout(content(n, step) + GRIP * 2.0, 1 << 2 | 1 << 5);
        let mut ys: Vec<f32> = (0..n).map(|i| center(i, step).1).collect();
        assert!(center(2, step).1 > center(4, step).1);
        ys.sort_by(f32::total_cmp);
        assert!(ys.windows(2).all(|w| w[1] - w[0] >= BTN_R * 2.0), "{ys:?}");
        layout(0.0, 0);
    }
}
