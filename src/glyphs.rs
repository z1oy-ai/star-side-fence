//! Набор значков для кнопок и мини-групп. Рисуются линиями на сетке 24×24.
//! Мини-язык: M x y — перейти, L x y… — линии, Z — замкнуть, C x y r — круг,
//! D x y r — залитый кружок, Q cx cy x y — дуга.
use crate::draw::solid;
use crate::pack::PACK;
use tiny_skia::*;

pub const GLYPHS: [&str; 24] = [
    // дом, поиск, плюс, чат
    "M 3 11 L 12 3.5 21 11 M 5.5 9.5 L 5.5 20.5 10 20.5 10 14.5 14 14.5 14 20.5 18.5 20.5 18.5 9.5",
    "C 10.5 10.5 6.5 M 15.5 15.5 L 21 21",
    "M 12 4 L 12 20 M 4 12 L 20 12",
    "M 12 3.5 Q 21 3.5 21 12 Q 21 20.5 12 20.5 L 4 20.5 5.5 16.5 Q 3 14.5 3 12 Q 3 3.5 12 3.5 Z",
    // человек, звезда, сердце, настройки
    "C 12 8 4 M 4.5 20.5 Q 5 14.5 12 14.5 Q 19 14.5 19.5 20.5 Z",
    "M 12 3 L 14.7 9 21 9.6 16.2 13.8 17.6 20.2 12 16.9 6.4 20.2 7.8 13.8 3 9.6 9.3 9 Z",
    "M 12 20 Q 3 14 3 8.5 Q 3 4.5 7.5 4.5 Q 10.5 4.5 12 7.5 Q 13.5 4.5 16.5 4.5 Q 21 4.5 21 8.5 Q 21 14 12 20 Z",
    "C 12 12 3.2 C 12 12 7 M 12 2.5 L 12 5 M 12 19 L 12 21.5 M 2.5 12 L 5 12 M 19 12 L 21.5 12",
    // музыка, игры, папка, сеть
    "M 9 18 L 9 5 19 3.5 19 16 C 6.5 18 2.5 C 16.5 16 2.5",
    "M 7 7 L 17 7 Q 22 7 22 14 Q 22 19 19 18.5 L 15.5 15 8.5 15 5 18.5 Q 2 19 2 14 Q 2 7 7 7 Z M 7 9.5 L 7 13 M 5.3 11.2 L 8.8 11.2 D 16 10.5 1 D 18 12.5 1",
    "M 3 5.5 L 9.5 5.5 11.5 8 21 8 21 19 3 19 Z",
    "C 12 12 9 M 3 12 L 21 12 M 12 3 Q 6.5 12 12 21 M 12 3 Q 17.5 12 12 21",
    // камера, корзина, книга, код
    "M 3 7.5 L 7.5 7.5 9 5 15 5 16.5 7.5 21 7.5 21 19 3 19 Z C 12 13 3.5",
    "M 2.5 3.5 L 5.5 3.5 8 15 18.5 15 21 7 6.3 7 D 9.5 19.5 1.6 D 17 19.5 1.6",
    "M 12 6 Q 8 3 3 4.5 L 3 19 Q 8 17.5 12 20 Q 16 17.5 21 19 L 21 4.5 Q 16 3 12 6 L 12 20",
    "M 8 6.5 L 2.5 12 8 17.5 M 16 6.5 L 21.5 12 16 17.5 M 14 4.5 L 10 19.5",
    // почта, колокол, плей, закладка
    "M 3 5.5 L 21 5.5 21 18.5 3 18.5 Z M 3.5 6 L 12 13 20.5 6",
    "M 5 17 Q 6.5 15 6.5 10 Q 6.5 4 12 4 Q 17.5 4 17.5 10 Q 17.5 15 19 17 Z M 10 20 Q 12 22 14 20",
    "M 7 4.5 L 19.5 12 7 19.5 Z",
    "M 6 3.5 L 18 3.5 18 20.5 12 16 6 20.5 Z",
    // монитор, молния, документ, сетка
    "M 3 4 L 21 4 21 16 3 16 Z M 12 16 L 12 20 M 7.5 20.5 L 16.5 20.5",
    "M 13 2.5 L 4.5 13.5 11 13.5 10 21.5 19 10 12.5 10 Z",
    "M 5.5 3 L 14 3 18.5 7.5 18.5 21 5.5 21 Z M 14 3 L 14 7.5 18.5 7.5 M 8.5 12 L 15.5 12 M 8.5 16 L 15.5 16",
    "M 4 4 L 10 4 10 10 4 10 Z M 14 4 L 20 4 20 10 14 10 Z M 4 14 L 10 14 10 20 4 20 Z M 14 14 L 20 14 20 20 14 20 Z",
];

/// Сколько всего значков: линейные и залитые.
pub fn count() -> usize {
    GLYPHS.len() + PACK.len()
}

/// Контур из `pack.rs`: только абсолютные `M x y`, `L x y`, `Q`, `C` и `Z`.
fn outline(d: &str) -> Option<Path> {
    let mut p = PathBuilder::new();
    let mut words = d.split_ascii_whitespace();
    while let Some(cmd) = words.next() {
        let mut n = || words.next().and_then(|w| w.parse::<f32>().ok());
        match cmd {
            "M" => p.move_to(n()?, n()?),
            "L" => p.line_to(n()?, n()?),
            "Q" => p.quad_to(n()?, n()?, n()?, n()?),
            "C" => p.cubic_to(n()?, n()?, n()?, n()?, n()?, n()?),
            "Z" => p.close(),
            _ => return None,
        }
    }
    p.finish()
}

fn solid_icon(n: usize, side: u32, color: [u8; 3]) -> Pixmap {
    let side = side.max(1);
    let mut pm = Pixmap::new(side, side).unwrap();
    let (_, d, evenodd) = PACK[n % PACK.len()];
    let rule = if evenodd { FillRule::EvenOdd } else { FillRule::Winding };
    if let Some(path) = outline(d) {
        let ts = Transform::from_scale(side as f32 / 24.0, side as f32 / 24.0);
        pm.fill_path(&path, &solid(color[0], color[1], color[2], 255), rule, ts, None);
    }
    pm
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_pack_icon_draws() {
        for n in super::GLYPHS.len()..super::count() {
            let pm = super::line_icon(n, 24, [255; 3]);
            assert!(pm.pixels().iter().any(|p| p.alpha() > 0), "значок {n}");
        }
    }
}

/// Значок кнопки Claude: облачко с искрой. Номер вне набора, чтобы не сдвигать выбранные значки.
pub const AI_CHAT: usize = 1000;
const AI_CHAT_PATH: &str = "M 12 3.5 Q 21 3.5 21 12 Q 21 20.5 12 20.5 L 4 20.5 5.5 16.5 Q 3 14.5 3 12 Q 3 3.5 12 3.5 Z M 12 7.5 Q 12.8 11.2 16.5 12 Q 12.8 12.8 12 16.5 Q 11.2 12.8 7.5 12 Q 11.2 11.2 12 7.5 Z";

/// Значок `n`, нарисованный цветом `color` на квадрате `side`×`side` пикселей.
pub fn line_icon(n: usize, side: u32, color: [u8; 3]) -> Pixmap {
    if n >= GLYPHS.len() && n != AI_CHAT {
        return solid_icon(n - GLYPHS.len(), side, color);
    }
    let side = side.max(1);
    let mut pm = Pixmap::new(side, side).unwrap();
    let ts = Transform::from_scale(side as f32 / 24.0, side as f32 / 24.0);
    let paint = solid(color[0], color[1], color[2], 255);
    let mut path = PathBuilder::new();
    let mut dots = PathBuilder::new();
    let d = if n == AI_CHAT { AI_CHAT_PATH } else { GLYPHS[n % GLYPHS.len()] };
    let mut words = d.split_whitespace().peekable();
    let mut cmd = "";
    while let Some(&w) = words.peek() {
        if w.parse::<f32>().is_err() {
            cmd = w;
            words.next();
            if cmd == "Z" {
                path.close();
            }
            continue;
        }
        let mut num = || words.next().and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
        match cmd {
            "M" => {
                let (x, y) = (num(), num());
                path.move_to(x, y);
            }
            "L" => {
                let (x, y) = (num(), num());
                path.line_to(x, y);
            }
            "Q" => {
                let (cx, cy, x, y) = (num(), num(), num(), num());
                path.quad_to(cx, cy, x, y);
            }
            "C" => {
                let (x, y, r) = (num(), num(), num());
                path.push_circle(x, y, r);
            }
            "D" => {
                let (x, y, r) = (num(), num(), num());
                dots.push_circle(x, y, r);
            }
            _ => {
                num();
            }
        }
    }
    let stroke = Stroke { width: 1.9, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
    if let Some(p) = path.finish() {
        pm.stroke_path(&p, &paint, &stroke, ts, None);
    }
    if let Some(p) = dots.finish() {
        pm.fill_path(&p, &paint, FillRule::Winding, ts, None);
    }
    pm
}
