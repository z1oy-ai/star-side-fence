//! Карточки уведомлений и окно «Уведомления и новости».
use crate::draw::{fill, rrect, solid};
use crate::feed::Card;
use crate::glyphs::line_icon;
use crate::ui::{palette, Align, Canvas, Fonts, ACCENT};
use std::collections::HashMap;
use tiny_skia::*;

/// Обложки по адресу.
pub type Images = HashMap<String, Pixmap>;

pub const PAD: f32 = 12.0;
pub const CARD_W: f32 = 340.0;
pub const CARD_H: f32 = 92.0;
pub const GAP: f32 = 4.0;
pub const W: f32 = 400.0;
pub const H: f32 = 500.0;
pub const ROW: f32 = 66.0;
pub const VISIBLE: usize = 5; // шестая строка залезала на кнопки
pub const TABS: [&str; 3] = ["Уведомления", "Скидки", "Новости"];

/// Цвет кружка по источнику.
fn tone(source: &str) -> [u8; 3] {
    match source {
        "Скидки Steam" => [46, 160, 90],
        "Новости игр" => [232, 120, 50],
        _ => ACCENT,
    }
}

/// Переносит текст по словам не больше чем на `lines` строк.
fn wrap(cv: &Canvas, text: &str, size: f32, bold: bool, width: f32, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut words = text.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if line.is_empty() || cv.fit(&next, size, bold, width) == next {
            line = next;
            continue;
        }
        if out.len() + 1 == lines {
            // остальное не влезет — обрезаем с многоточием
            line = std::iter::once(next).chain(words.map(str::to_string)).collect::<Vec<_>>().join(" ");
            break;
        }
        out.push(std::mem::replace(&mut line, word.to_string()));
    }
    if !line.is_empty() {
        out.push(cv.fit(&line, size, bold, width));
    }
    out
}

fn shadow(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let ts = Transform::from_scale(cv.s, cv.s);
    for i in 1..6 {
        let g = i as f32 * 1.8;
        fill(&mut cv.pm, &rrect(x - g, y - g + 3.0, w + g * 2.0, h + g * 2.0, r + g), &solid(0, 0, 0, 7), ts);
    }
}

/// Обложка игры, а если её нет — значок источника в цветном круге. Центр — (cx, cy).
fn badge(cv: &mut Canvas, card: &Card, images: &Images, cx: f32, cy: f32, width: f32) {
    if let Some(img) = images.get(&card.image) {
        let height = width * img.height() as f32 / img.width() as f32;
        let (x, y) = (cx - width / 2.0, cy - height / 2.0);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        let k = width * cv.s / img.width() as f32;
        // узор задаётся в координатах пути, поэтому переводим в логические
        let tr = Transform::from_row(k / cv.s, 0.0, 0.0, k / cv.s, x, y);
        paint.shader = Pattern::new(img.as_ref(), SpreadMode::Pad, FilterQuality::Bicubic, 1.0, tr);
        fill(&mut cv.pm, &rrect(x, y, width, height, 6.0), &paint, Transform::from_scale(cv.s, cv.s));
        return;
    }
    let c = tone(&card.source);
    cv.dot(cx, cy, 19.0, [c[0], c[1], c[2], 45]);
    let glyph = match card.source.as_str() {
        "Скидки Steam" => 13,
        "Новости игр" => 14,
        _ => 17,
    };
    let side = (20.0 * cv.s).round() as u32;
    let icon = line_icon(glyph, side, c);
    let at = ((cx * cv.s - side as f32 / 2.0).round() as i32, (cy * cv.s - side as f32 / 2.0).round() as i32);
    cv.pm.draw_pixmap(at.0, at.1, icon.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}

/// Стопка всплывающих карточек. `left[i]` — сколько времени у карточки осталось (0..1).
pub fn toasts(s: f32, dark: bool, fonts: &Fonts, cards: &[(&Card, f32)], images: &Images, hover: Option<usize>) -> Pixmap {
    let n = cards.len().max(1) as f32;
    let (w, h) = (CARD_W + PAD * 2.0, n * CARD_H + (n - 1.0) * GAP + PAD * 2.0);
    let pm = Pixmap::new((w * s).round() as u32, (h * s).round() as u32).unwrap();
    let mut cv = Canvas { pm, s, fonts };
    let p = palette(dark);
    for (i, (card, left)) in cards.iter().enumerate() {
        let (x, y) = (PAD, PAD + i as f32 * (CARD_H + GAP));
        shadow(&mut cv, x, y, CARD_W, CARD_H, 18.0);
        cv.rect((x, y, CARD_W, CARD_H), 18.0, p.line);
        cv.rect((x + 1.0, y + 1.0, CARD_W - 2.0, CARD_H - 2.0), 17.0, if hover == Some(i) { p.over } else { p.card });
        badge(&mut cv, card, images, x + 44.0, y + CARD_H / 2.0, 64.0);
        let tx = x + 86.0;
        let source = cv.fit(&card.source, 11.0, true, CARD_W - 130.0);
        cv.text(&source, tx, y + 17.0, 11.0, true, tone(&card.source), Align::Left);
        cv.text("×", x + CARD_W - 18.0, y + 17.0, 17.0, false, p.dim, Align::Center);
        let title = cv.fit(&card.title, 13.5, true, CARD_W - 100.0);
        cv.text(&title, tx, y + 37.0, 13.5, true, p.main, Align::Left);
        for (k, line) in wrap(&cv, &card.body, 12.0, false, CARD_W - 100.0, 2).iter().enumerate() {
            cv.text(line, tx, y + 56.0 + k as f32 * 16.0, 12.0, false, p.dim, Align::Left);
        }
        let bar = (CARD_W - 40.0) * left.clamp(0.0, 1.0);
        if bar > 3.0 {
            cv.rect((x + 20.0, y + CARD_H - 5.0, bar, 2.5), 1.2, tone(&card.source));
        }
    }
    cv.pm
}

/// Какая карточка под точкой и попали ли в крестик.
pub fn toast_hit(count: usize, px: f32, py: f32) -> Option<(usize, bool)> {
    let (x, y) = (px - PAD, py - PAD);
    if !(0.0..CARD_W).contains(&x) || y < 0.0 {
        return None;
    }
    let i = (y / (CARD_H + GAP)) as usize;
    let inside = y - i as f32 * (CARD_H + GAP);
    (i < count && inside < CARD_H).then_some((i, x > CARD_W - 36.0 && inside < 34.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Tab(usize),
    Row(usize),
    Clear,
    Refresh,
    Close,
}

pub fn hit(px: f32, py: f32, tab: usize, scroll: usize, len: usize) -> Option<Hit> {
    let (x, y) = (px - PAD, py - PAD);
    let inner = W - PAD * 2.0;
    if (12.0..40.0).contains(&y) && x > inner - 40.0 {
        return Some(Hit::Close);
    }
    if (50.0..82.0).contains(&y) && (14.0..inner - 14.0).contains(&x) {
        return Some(Hit::Tab(((x - 14.0) / ((inner - 28.0) / 3.0)) as usize % 3));
    }
    let rows = 92.0..92.0 + VISIBLE as f32 * ROW;
    if rows.contains(&y) && (10.0..inner - 10.0).contains(&x) {
        let i = scroll + ((y - 92.0) / ROW) as usize;
        return (i < len).then_some(Hit::Row(i));
    }
    if y > H - PAD * 2.0 - 46.0 && y < H - PAD * 2.0 - 12.0 && (14.0..inner - 14.0).contains(&x) {
        // «Очистить» есть только у уведомлений
        return Some(if tab == 0 && x >= inner / 2.0 { Hit::Clear } else { Hit::Refresh });
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub fn center(s: f32, dark: bool, fonts: &Fonts, tab: usize, cards: &[Card], scroll: usize, hover: Option<Hit>, loading: bool, images: &Images) -> Pixmap {
    let pm = Pixmap::new((W * s).round() as u32, (H * s).round() as u32).unwrap();
    let mut cv = Canvas { pm, s, fonts };
    let p = palette(dark);
    let (x, y, w, h) = (PAD, PAD, W - PAD * 2.0, H - PAD * 2.0);
    shadow(&mut cv, x, y, w, h, 20.0);
    cv.rect((x, y, w, h), 20.0, p.line);
    cv.rect((x + 1.0, y + 1.0, w - 2.0, h - 2.0), 19.0, p.bg);
    cv.text("Уведомления и новости", x + 18.0, y + 27.0, 15.0, true, p.main, Align::Left);
    cv.text("×", x + w - 22.0, y + 26.0, 19.0, false, if hover == Some(Hit::Close) { p.main } else { p.dim }, Align::Center);
    let each = (w - 28.0) / 3.0;
    cv.rect((x + 14.0, y + 50.0, w - 28.0, 32.0), 10.0, p.seg);
    for (i, name) in TABS.iter().enumerate() {
        let r = (x + 14.0 + i as f32 * each, y + 50.0, each, 32.0);
        if i == tab {
            cv.accent(r, 10.0);
        } else if hover == Some(Hit::Tab(i)) {
            cv.rect(r, 10.0, p.over);
        }
        cv.text(name, r.0 + each / 2.0, r.1 + 16.0, 12.5, i == tab, if i == tab { [255, 255, 255] } else { p.main }, Align::Center);
    }
    if cards.is_empty() {
        let text = match tab {
            0 => "Пока тихо — новых уведомлений нет",
            _ if loading => "Загружаю…",
            _ => "Не получилось загрузить. Нажмите «Обновить»",
        };
        cv.text(text, x + w / 2.0, y + 220.0, 13.0, false, p.dim, Align::Center);
    }
    for (row, (i, card)) in cards.iter().enumerate().skip(scroll).take(VISIBLE).enumerate() {
        let ry = y + 92.0 + row as f32 * ROW;
        cv.rect((x + 10.0, ry + 2.0, w - 20.0, ROW - 4.0), 14.0, if hover == Some(Hit::Row(i)) { p.over } else { p.card });
        badge(&mut cv, card, images, x + 52.0, ry + ROW / 2.0, 68.0);
        let title = cv.fit(&card.title, 13.0, true, w - 118.0);
        cv.text(&title, x + 96.0, ry + 22.0, 13.0, true, p.main, Align::Left);
        let sub = match tab {
            0 => format!("{} · {}", card.source, card.body),
            _ => card.body.clone(),
        };
        let sub = cv.fit(&sub, 11.5, false, w - 118.0);
        cv.text(&sub, x + 96.0, ry + 43.0, 11.5, false, p.dim, Align::Left);
    }
    let refresh = if loading { "Обновляю…" } else { "Обновить" };
    let half = w / 2.0 - 18.0;
    let mut bottom = vec![(Hit::Refresh, refresh, x + 14.0, if tab == 0 { half } else { w - 28.0 })];
    if tab == 0 {
        bottom.push((Hit::Clear, "Очистить", x + w / 2.0 + 4.0, half));
    }
    for (kind, label, bx, bw) in bottom {
        cv.rect((bx, y + h - 46.0, bw, 34.0), 10.0, if hover == Some(kind) { p.over } else { p.card });
        cv.text(label, bx + bw / 2.0, y + h - 29.0, 12.5, true, p.main, Align::Center);
    }
    cv.pm
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Кнопки внизу должны нажиматься и при длинном списке.
    #[test]
    fn bottom_buttons_are_not_covered() {
        let y = H - PAD - 29.0;
        for len in [0, 3, 30] {
            assert_eq!(hit(PAD + 60.0, y, 0, 0, len), Some(Hit::Refresh));
            assert_eq!(hit(W - PAD - 60.0, y, 0, 0, len), Some(Hit::Clear));
            assert_eq!(hit(W - PAD - 60.0, y, 1, 0, len), Some(Hit::Refresh));
        }
    }
}
