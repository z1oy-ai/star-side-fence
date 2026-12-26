//! Всплывающее окошко папки: разметка и отрисовка.
use crate::ui::{palette, Align, Canvas, Fonts, ACCENT};
use tiny_skia::*;

pub const W: f32 = 340.0;
pub const H: f32 = 430.0;
const TOP: f32 = 52.0;
const ROW: f32 = 36.0;
pub const VISIBLE: usize = ((H - TOP - 30.0) / ROW) as usize;

pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub icon: Option<Pixmap>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit { Back, Close, Row(usize), Empty }

pub fn hit(px: f32, py: f32, scroll: usize, len: usize) -> Hit {
    if py < TOP {
        return match px {
            x if x < 48.0 => Hit::Back,
            x if x > W - 44.0 => Hit::Close,
            _ => Hit::Empty,
        };
    }
    let i = ((py - TOP) / ROW) as usize;
    if i < VISIBLE && scroll + i < len { Hit::Row(scroll + i) } else { Hit::Empty }
}

/// Прямоугольник имени в строке — туда ставится поле переименования.
pub fn name_rect(row_on_screen: usize) -> (f32, f32, f32, f32) {
    (46.0, TOP + row_on_screen as f32 * ROW + 6.0, W - 62.0, 24.0)
}

#[allow(clippy::too_many_arguments)]
pub fn render(s: f32, dark: bool, fonts: &Fonts, title: &str, can_back: bool, entries: &[Entry], scroll: usize, hover: Hit) -> Pixmap {
    let pm = Pixmap::new((W * s).round() as u32, (H * s).round() as u32).unwrap();
    let mut cv = Canvas { pm, s, fonts };
    let p = palette(dark);
    cv.pm.fill(Color::from_rgba8(p.bg[0], p.bg[1], p.bg[2], 255));
    cv.rect((0.0, 0.0, W, TOP - 6.0), 0.0, p.side);

    if can_back {
        if hover == Hit::Back {
            cv.rect((10.0, 9.0, 28.0, 28.0), 8.0, p.over);
        }
        cv.text("‹", 24.0, 21.0, 22.0, false, p.main, Align::Center);
    }
    let title = cv.fit(title, 14.0, true, W - 100.0);
    cv.text(&title, W / 2.0, 23.0, 14.0, true, p.main, Align::Center);
    if hover == Hit::Close {
        cv.rect((W - 38.0, 9.0, 28.0, 28.0), 8.0, [232, 80, 80]);
    }
    cv.text("×", W - 24.0, 22.0, 17.0, false, if hover == Hit::Close { [255, 255, 255] } else { p.main }, Align::Center);

    if entries.is_empty() {
        cv.text("Здесь пусто", W / 2.0, H / 2.0, 13.0, false, p.dim, Align::Center);
    }
    for (n, (i, e)) in entries.iter().enumerate().skip(scroll).take(VISIBLE).enumerate() {
        let y = TOP + n as f32 * ROW;
        if hover == Hit::Row(i) {
            cv.rect((8.0, y + 1.0, W - 16.0, ROW - 2.0), 9.0, p.over);
        }
        match &e.icon {
            Some(img) => {
                let k = 20.0 * s / img.width().max(1) as f32;
                let tr = Transform::from_row(k, 0.0, 0.0, k, 17.0 * s, (y + 8.0) * s);
                let pp = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
                cv.pm.draw_pixmap(0, 0, img.as_ref(), &pp, tr, None);
            }
            None if e.dir => {
                cv.rect((17.0, y + 10.0, 9.0, 6.0), 2.0, ACCENT);
                cv.rect((17.0, y + 13.0, 20.0, 14.0), 3.0, ACCENT);
            }
            None => cv.rect((20.0, y + 8.0, 15.0, 20.0), 3.0, p.dim),
        }
        let name = cv.fit(&e.name, 13.0, false, W - 66.0);
        cv.text(&name, 48.0, y + ROW / 2.0, 13.0, false, p.main, Align::Left);
    }
    if entries.len() > VISIBLE {
        let track = VISIBLE as f32 * ROW;
        let size = (track * VISIBLE as f32 / entries.len() as f32).max(24.0);
        let pos = (track - size) * scroll as f32 / (entries.len() - VISIBLE) as f32;
        cv.rect((W - 6.0, TOP + pos, 3.0, size), 1.5, p.line);
    }
    let count = format!("Элементов: {}  ·  правый клик — действия", entries.len());
    cv.text(&count, W / 2.0, H - 14.0, 11.0, false, p.dim, Align::Center);
    cv.pm
}
