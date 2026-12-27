//! Значок приложения: рисуется кодом и сохраняется в assets/app.ico (`cargo run` не на Windows).
use crate::draw::{fill, rrect, solid};
use tiny_skia::*;

fn star(cx: f32, cy: f32, r: f32) -> Path {
    let k = r * 0.2;
    let mut p = PathBuilder::new();
    p.move_to(cx, cy - r);
    p.quad_to(cx + k, cy - k, cx + r, cy);
    p.quad_to(cx + k, cy + k, cx, cy + r);
    p.quad_to(cx - k, cy + k, cx - r, cy);
    p.quad_to(cx - k, cy - k, cx, cy - r);
    p.close();
    p.finish().unwrap()
}

/// Значок `side`×`side`: звезда панели на цветной плитке.
pub fn draw(side: u32) -> Pixmap {
    let mut pm = Pixmap::new(side, side).unwrap();
    let ts = Transform::from_scale(side as f32 / 256.0, side as f32 / 256.0);
    let tile = rrect(8.0, 8.0, 240.0, 240.0, 60.0);
    let stop = |at, r, g, b| GradientStop::new(at, Color::from_rgba8(r, g, b, 255));
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.shader = LinearGradient::new(
        Point::from_xy(30.0, 8.0),
        Point::from_xy(210.0, 248.0),
        vec![stop(0.0, 132, 118, 255), stop(0.55, 58, 40, 150), stop(1.0, 238, 84, 104)],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    pm.fill_path(&tile, &paint, FillRule::Winding, ts, None);
    fill(&mut pm, &star(128.0, 132.0, 98.0), &solid(20, 8, 60, 70), ts);
    fill(&mut pm, &star(128.0, 128.0, 98.0), &solid(255, 255, 255, 255), ts);
    pm
}

fn straight(pm: &Pixmap) -> impl Iterator<Item = [u8; 4]> + '_ {
    pm.pixels().iter().map(|p| {
        let c = p.demultiply();
        [c.blue(), c.green(), c.red(), c.alpha()]
    })
}

/// Картинка для ICO: мелкие — как BMP (их понимают все инструменты), 256 — как PNG.
fn entry(side: u32) -> Vec<u8> {
    let pm = draw(side);
    if side >= 256 {
        return pm.encode_png().unwrap();
    }
    let mut out = Vec::new();
    for v in [40, side, side * 2] {
        out.extend(v.to_le_bytes());
    }
    out.extend([1, 0, 32, 0]);
    out.extend([0u8; 24]);
    let px: Vec<[u8; 4]> = straight(&pm).collect();
    for row in px.chunks_exact(side as usize).rev() {
        out.extend(row.iter().flatten());
    }
    out.extend(vec![0u8; (side.div_ceil(32) * 4 * side) as usize]); // маска прозрачности
    out
}

pub fn ico() -> Vec<u8> {
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let images: Vec<Vec<u8>> = sizes.iter().map(|&s| entry(s)).collect();
    let mut out = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len();
    for (&s, data) in sizes.iter().zip(&images) {
        let dim = if s >= 256 { 0 } else { s as u8 };
        out.extend([dim, dim, 0, 0, 1, 0, 32, 0]);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((offset as u32).to_le_bytes());
        offset += data.len();
    }
    images.iter().for_each(|d| out.extend(d));
    out
}
