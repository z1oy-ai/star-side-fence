//! Горизонтальное меню мини-группы: белое, цветное или тёмное.
use crate::draw::{fill, rrect, solid, stroke};
use crate::glass::{self, Glass};
use crate::items::Look;
use crate::glyphs::line_icon;
use crate::ui::{Align, Canvas, Fonts};
use tiny_skia::*;

pub const PAD: f32 = 16.0;
pub const H: f32 = 84.0;
const LEAD: f32 = 84.0;
pub const CELL: f32 = 70.0;
pub const STYLES: [&str; 5] = ["Белый", "Красный", "Тёмный", "Стекло", "Свой"];
pub const OWN: usize = 4; // только здесь меняются цвета
pub const ANIMATIONS: [&str; 5] = ["Выезд", "Пружина", "Проявление", "Всплытие", "Без"];
pub const VISIBLE: usize = 8; // ячеек видно сразу, дальше — колесо мыши
const RED: [u8; 3] = [204, 22, 48];

pub enum Picture<'a> {
    Glyph(usize),
    Image(&'a Pixmap),
}

pub struct Cell<'a> {
    pub picture: Picture<'a>,
    pub label: String,
}

pub fn width(n: usize) -> f32 {
    LEAD + CELL * n as f32 + 14.0
}

/// Левый край ячейки `i` внутри окна.
pub fn cell_x(i: f32) -> f32 {
    PAD + LEAD + CELL * i
}

pub enum Hit { Lead, Cell(usize), Nothing }

pub fn hit(n: usize, x: f32, y: f32) -> Hit {
    if y < PAD || y > PAD + H {
        return Hit::Nothing;
    }
    if x >= PAD && x < PAD + LEAD {
        return Hit::Lead;
    }
    let i = (x - cell_x(0.0)) / CELL;
    if i >= 0.0 && (i as usize) < n { Hit::Cell(i as usize) } else { Hit::Nothing }
}

fn draw_picture(cv: &mut Canvas, p: &Picture, cx: f32, cy: f32, size: f32, color: [u8; 3]) {
    let s = cv.s;
    let side = (size * s).round().max(1.0);
    let (x, y) = ((cx * s - side / 2.0).round(), (cy * s - side / 2.0).round());
    let pp = PixmapPaint { quality: FilterQuality::Bicubic, ..PixmapPaint::default() };
    match p {
        Picture::Glyph(g) => {
            let ic = line_icon(*g, side as u32, color);
            cv.pm.draw_pixmap(x as i32, y as i32, ic.as_ref(), &pp, Transform::identity(), None);
        }
        Picture::Image(img) => {
            let k = side / img.width().max(img.height()) as f32;
            cv.pm.draw_pixmap(0, 0, (*img).as_ref(), &pp, Transform::from_row(k, 0.0, 0.0, k, x, y), None);
        }
    }
}

/// `open` — 0..1, насколько меню выехало; `glow` — положение подсветки (в ячейках) и её яркость.
#[allow(clippy::too_many_arguments)]
pub fn render(s: f32, round: f32, style: usize, fonts: &Fonts, lead: &Picture, cells: &[Cell], glow: (f32, f32), open: f32, from_right: bool, glass: Option<(Glass, &Pixmap)>, more: (bool, bool), look: &Look) -> Pixmap {
    let round = look.round.map_or(round, |r| r as f32 / 100.0);
    // на тёмном — светлый текст и наоборот
    let contrast = |c: [u8; 3]| -> [u8; 3] {
        let light = 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
        if light > 150.0 { [36, 34, 42] } else { [250, 250, 252] }
    };
    let full = width(cells.len());
    let pm = Pixmap::new(((full + PAD * 2.0) * s).round() as u32, ((H + PAD * 2.0) * s).round() as u32).unwrap();
    let mut cv = Canvas { pm, s, fonts };
    let ts = Transform::from_scale(s, s);

    let (bg, ink, accent): ([u8; 3], [u8; 3], [u8; 3]) = match style {
        1 => (RED, [255, 255, 255], [255, 255, 255]),
        2 => ([42, 42, 44], [225, 224, 228], [222, 40, 62]),
        3 => match glass {
            Some((g, _)) if !g.dark => ([253, 252, 253], [30, 28, 36], [30, 28, 36]),
            _ => ([60, 60, 70], [255, 255, 255], [255, 255, 255]),
        },
        _ => ([253, 252, 253], [46, 44, 50], RED),
    };
    // свои цвета — только в стиле «Свой», остальные стили всегда одинаковые
    let own_bg = (style == OWN).then(|| look.bg.unwrap_or([34, 32, 44]));
    let own_accent = (style == OWN).then(|| look.accent.unwrap_or([108, 99, 232]));
    let ink = own_bg.map_or(ink, contrast);
    let bg = own_bg.unwrap_or(bg);
    let accent = own_accent.unwrap_or(accent);
    // пилюля «выезжает» из своей кнопки
    let t = open.clamp(0.0, 1.0);
    let smooth = 1.0 - (1.0 - t).powi(3);
    let e = match look.anim {
        0 => smooth,
        1 => {
            let x = t - 1.0;
            1.0 + 2.4 * x.powi(3) + 1.4 * x.powi(2)
        }
        _ => 1.0,
    };
    // при перелёте пружины пилюля не выходит за окно
    let w = (H + (full - H) * e).min(full + PAD - 2.0);
    let x0 = if from_right { PAD + full - w } else { PAD };
    let radius = (H / 2.0 * round).max(0.5);
    for n in (1..=12).rev() {
        let g = n as f32;
        fill(&mut cv.pm, &rrect(x0 - g, PAD - g + 6.0, w + g * 2.0, H + g * 2.0, radius + g), &solid(40, 8, 24, 5), ts);
    }
    let body = rrect(x0, PAD, w, H, radius);
    match glass {
        Some((g, back)) if style == 3 => {
            let px = body.clone().transform(ts).unwrap();
            glass::paint(&mut cv.pm, &px, back, g, s);
        }
        _ => fill(&mut cv.pm, &body, &solid(bg[0], bg[1], bg[2], 255), ts),
    }

    let visible = |from: f32, to: f32| from >= x0 - 1.0 && to <= x0 + w + 1.0;
    let (pos, power) = glow;
    if power > 0.01 && e >= 0.99 {
        let x = cell_x(pos);
        match style {
            // белая и красная: плитка под пунктом
            0 | OWN => {
                fill(&mut cv.pm, &rrect(x + 4.0, PAD + 8.0, CELL - 8.0, H - 16.0, (radius - 8.0).clamp(3.0, 24.0)), &solid(accent[0], accent[1], accent[2], (30.0 * power) as u8), ts);
            }
            1 => {
                fill(&mut cv.pm, &rrect(x + 3.0, PAD + 6.0, CELL - 6.0, H - 12.0, (radius - 6.0).clamp(3.0, 26.0)), &solid(0, 0, 0, (38.0 * power) as u8), ts);
            }
            3 => {
                fill(&mut cv.pm, &rrect(x + 3.0, PAD + 6.0, CELL - 6.0, H - 12.0, (radius - 6.0).clamp(3.0, 26.0)), &solid(255, 255, 255, (55.0 * power) as u8), ts);
            }
            // тёмная: красная волна, обтекающая пункт
            _ => {
                let (top, bot) = (PAD + 6.0, PAD + H - 7.0);
                let mut p = PathBuilder::new();
                p.move_to((x - 30.0).max(PAD + LEAD - 10.0), bot);
                p.cubic_to(x + 6.0, bot, x - 2.0, top, x + CELL / 2.0, top);
                p.cubic_to(x + CELL + 2.0, top, x + CELL - 6.0, bot, (x + CELL + 30.0).min(PAD + full - 20.0), bot);
                if let Some(path) = p.finish() {
                    stroke(&mut cv.pm, &path, &solid(accent[0], accent[1], accent[2], (255.0 * power) as u8), 2.0, ts);
                }
            }
        }
        if style != 2 {
            cv.dot(x + CELL / 2.0, PAD + H - 11.0, 2.6, [accent[0], accent[1], accent[2], (255.0 * power) as u8]);
        }
    }

    // круглая кнопка группы
    let lx = if from_right { PAD + full - w } else { PAD };
    let (cx, cy) = (lx + H / 2.0, PAD + H / 2.0);
    let (disc, mark) = match style {
        1 => ([255, 255, 255], RED),
        2 => ([52, 51, 54], [222, 40, 62]),
        3 => ([255, 255, 255], [40, 38, 52]),
        _ => (RED, [255, 255, 255]),
    };
    let (disc, mark) = own_accent.map_or((disc, mark), |a| (a, contrast(a)));
    // кнопка отстоит от края на 12, значит и радиус у неё на 12 меньше
    let lead_r = (radius - 12.0).clamp(3.0, 30.0);
    fill(&mut cv.pm, &rrect(cx - 31.0, cy - 29.0, 62.0, 62.0, lead_r), &solid(0, 0, 0, 40), ts);
    fill(&mut cv.pm, &rrect(cx - 30.0, cy - 30.0, 60.0, 60.0, lead_r), &solid(disc[0], disc[1], disc[2], 255), ts);
    draw_picture(&mut cv, lead, cx, cy, 28.0, mark);

    for (i, c) in cells.iter().enumerate() {
        let x = cell_x(i as f32);
        if !visible(x, x + CELL) {
            continue;
        }
        let near = (1.0 - (pos - i as f32).abs()).max(0.0) * power;
        let lift = 2.0 * near;
        let color = if style == 2 && near > 0.5 { accent } else { ink };
        draw_picture(&mut cv, &c.picture, x + CELL / 2.0, PAD + 33.0 - lift, 24.0, color);
        let label = cv.fit(&c.label, 11.0, false, CELL - 8.0);
        cv.text(&label, x + CELL / 2.0, PAD + 58.0 - lift, 11.0, false, ink, Align::Center);
    }
    // стрелки: есть ещё пункты
    if e >= 1.0 {
        if more.0 {
            cv.text("‹", cell_x(0.0) - 4.0, PAD + H / 2.0, 18.0, true, ink, Align::Center);
        }
        if more.1 {
            cv.text("›", PAD + full - 8.0, PAD + H / 2.0, 18.0, true, ink, Align::Center);
        }
    }
    // проявление и всплытие действуют на всю картинку
    if look.anim == 3 && smooth < 1.0 {
        let mut moved = Pixmap::new(cv.pm.width(), cv.pm.height()).unwrap();
        let dy = ((1.0 - smooth) * 14.0 * s) as i32;
        moved.draw_pixmap(0, dy, cv.pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        cv.pm = moved;
    }
    if matches!(look.anim, 2 | 3) && smooth < 1.0 {
        cv.pm.data_mut().iter_mut().for_each(|v| *v = (*v as f32 * smooth) as u8);
    }
    if let Some(o) = look.opacity.filter(|&o| o < 100) {
        let k = o as u32;
        cv.pm.data_mut().iter_mut().for_each(|v| *v = (*v as u32 * k / 100) as u8);
    }
    cv.pm
}

/// Чёрная подсказка с хвостиком в сторону панели.
pub fn tooltip(s: f32, fonts: &Fonts, dark: bool, text: &str, tail_left: bool) -> Pixmap {
    let (w, h, tail) = (190.0, 40.0, 8.0);
    let mut cv = Canvas { pm: Pixmap::new(1, 1).unwrap(), s, fonts };
    let label = cv.fit(text, 13.0, true, w - 28.0);
    let font = &fonts.bold;
    use ab_glyph::{Font, ScaleFont};
    let em = font.units_per_em().unwrap_or(2048.0);
    let sf = font.as_scaled(ab_glyph::PxScale::from(13.0 * font.height_unscaled() / em));
    let body = label.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum::<f32>() + 28.0;
    cv.pm = Pixmap::new(((body + tail) * s).round() as u32, (h * s).round() as u32).unwrap();
    let ts = Transform::from_scale(s, s);
    let (bg, ink): ([u8; 3], [u8; 3]) = if dark { ([9, 9, 12], [242, 240, 245]) } else { ([250, 249, 252], [38, 34, 48]) };
    let x = if tail_left { tail } else { 0.0 };
    fill(&mut cv.pm, &rrect(x, 0.0, body, h, 12.0), &solid(bg[0], bg[1], bg[2], 255), ts);
    let (tip, base) = if tail_left { (0.0, tail + 1.0) } else { (body + tail, body - 1.0) };
    let mut p = PathBuilder::new();
    p.move_to(base, h / 2.0 - 8.0);
    p.line_to(tip, h / 2.0);
    p.line_to(base, h / 2.0 + 8.0);
    p.close();
    fill(&mut cv.pm, &p.finish().unwrap(), &solid(bg[0], bg[1], bg[2], 255), ts);
    cv.text(&label, x + body / 2.0, h / 2.0, 13.0, true, ink, Align::Center);
    cv.pm
}
