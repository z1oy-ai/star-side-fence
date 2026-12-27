//! «Жидкое стекло»: размытие того, что под окном, и преломление у краёв.
use tiny_skia::*;

#[derive(Clone, Copy)]
pub struct Glass {
    pub material: usize, // 1 матовое, 2 прозрачное, 3 размытие
    pub blur: f32,       // 0..1
    pub tint: f32,       // 0..1
    pub refract: f32,    // 0..1
    pub dark: bool,
}

pub const MATERIALS: [&str; 4] = ["Градиент", "Матовое", "Прозрачное", "Размытие"];

fn box_blur(src: &[[f32; 3]], w: usize, h: usize, r: usize, horizontal: bool) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0; 3]; w * h];
    let (len, lines) = if horizontal { (w, h) } else { (h, w) };
    let at = |line: usize, i: usize| if horizontal { line * w + i } else { i * w + line };
    let norm = 1.0 / (2 * r + 1) as f32;
    for line in 0..lines {
        let px = |i: isize| src[at(line, i.clamp(0, len as isize - 1) as usize)];
        let mut sum = [0.0f32; 3];
        for i in -(r as isize)..=r as isize {
            let p = px(i);
            (0..3).for_each(|c| sum[c] += p[c]);
        }
        for i in 0..len {
            out[at(line, i)] = [sum[0] * norm, sum[1] * norm, sum[2] * norm];
            let (add, sub) = (px(i as isize + r as isize + 1), px(i as isize - r as isize));
            (0..3).for_each(|c| sum[c] += add[c] - sub[c]);
        }
    }
    out
}

/// Расстояние от каждого пикселя фигуры до её края (приближённое, за два прохода).
fn distance(mask: &[u8], w: usize, h: usize) -> Vec<f32> {
    let mut d: Vec<f32> = mask.iter().map(|&a| if a > 127 { 1e4 } else { 0.0 }).collect();
    let near = |d: &mut Vec<f32>, x: usize, y: usize, dx: isize, dy: isize, cost: f32| {
        let (nx, ny) = (x as isize + dx, y as isize + dy);
        let v = if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize { 0.0 } else { d[ny as usize * w + nx as usize] };
        let i = y * w + x;
        d[i] = d[i].min(v + cost);
    };
    for y in 0..h {
        for x in 0..w {
            for (dx, dy, c) in [(-1, 0, 1.0), (0, -1, 1.0), (-1, -1, 1.414), (1, -1, 1.414)] {
                near(&mut d, x, y, dx, dy, c);
            }
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            for (dx, dy, c) in [(1, 0, 1.0), (0, 1, 1.0), (1, 1, 1.414), (-1, 1, 1.414)] {
                near(&mut d, x, y, dx, dy, c);
            }
        }
    }
    d
}

fn sample(img: &[[f32; 3]], w: usize, h: usize, x: f32, y: f32) -> [f32; 3] {
    let (x, y) = (x.clamp(0.0, w as f32 - 1.0), y.clamp(0.0, h as f32 - 1.0));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    std::array::from_fn(|c| {
        let top = img[y0 * w + x0][c] * (1.0 - fx) + img[y0 * w + x1][c] * fx;
        let bot = img[y1 * w + x0][c] * (1.0 - fx) + img[y1 * w + x1][c] * fx;
        top * (1.0 - fy) + bot * fy
    })
}

/// Накладывает стекло формы `shape` (в пикселях) на `pm`. `back` — снимок того, что под окном.
pub fn paint(pm: &mut Pixmap, shape: &Path, back: &Pixmap, g: Glass, s: f32) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    if back.width() as usize != w || back.height() as usize != h {
        return;
    }
    let Some(mut mask) = Mask::new(pm.width(), pm.height()) else { return };
    mask.fill_path(shape, FillRule::Winding, true, Transform::identity());
    let mask = mask.data();

    let raw: Vec<[f32; 3]> = back.data().chunks_exact(4).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    // сила размытия, преломление и ширина «линзы» для каждого материала
    let (radius, bend, lens) = match g.material {
        1 => (2.0 + 14.0 * g.blur, 0.5, 14.0),
        2 => (4.0 * g.blur, 1.0, 22.0),
        _ => (6.0 + 26.0 * g.blur, 0.2, 10.0),
    };
    let r = (radius * s / 1.7).round() as usize;
    let mut soft = raw;
    if r > 0 {
        for _ in 0..3 {
            soft = box_blur(&soft, w, h, r, true);
            soft = box_blur(&soft, w, h, r, false);
        }
    }
    let dist = distance(mask, w, h);
    let lens = lens * s;
    let power = bend * g.refract * 26.0 * s;
    let tint: f32 = if g.dark { 22.0 } else { 250.0 };
    let amount = match g.material {
        1 => 0.12 + 0.6 * g.tint,
        2 => 0.03 + 0.4 * g.tint,
        _ => 0.06 + 0.5 * g.tint,
    };
    let at = |x: isize, y: isize| dist[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize];

    let data = pm.data_mut();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if mask[i] == 0 {
                continue;
            }
            let d = dist[i];
            let (xi, yi) = (x as isize, y as isize);
            // нормаль наружу — против роста расстояния
            let (mut nx, mut ny) = (at(xi - 3, yi) - at(xi + 3, yi), at(xi, yi - 3) - at(xi, yi + 3));
            let len = (nx * nx + ny * ny).sqrt();
            if len > 0.001 {
                nx /= len;
                ny /= len;
            }
            let edge = (1.0 - d / lens).clamp(0.0, 1.0);
            let k = edge * edge * power;
            let mut col = sample(&soft, w, h, x as f32 + nx * k, y as f32 + ny * k);
            if g.material == 2 && k > 0.5 {
                // радужная кайма: красный и синий преломляются по-разному
                col[0] = sample(&soft, w, h, x as f32 + nx * k * 1.18, y as f32 + ny * k * 1.18)[0];
                col[2] = sample(&soft, w, h, x as f32 + nx * k * 0.82, y as f32 + ny * k * 0.82)[2];
            }
            if g.material == 3 {
                let grey = (col[0] + col[1] + col[2]) / 3.0;
                col = col.map(|c| grey + (c - grey) * 1.35); // чуть насыщеннее
            }
            // блик по краю: ярче сверху слева и снизу справа
            let light = ((-nx - ny) * 0.707).abs();
            let rim = (1.0 - d / (1.6 * s)).clamp(0.0, 1.0) * (0.25 + 0.75 * light);
            let glow = edge * edge * 0.10;
            let grain = if g.material == 1 { ((x * 7919 + y * 104729) % 17) as f32 - 8.0 } else { 0.0 };
            let a = mask[i] as f32 / 255.0;
            for c in 0..3 {
                let mut v = col[c] * (1.0 - amount) + tint * amount + grain;
                v += (255.0 - v) * (rim * 0.75 + glow);
                data[i * 4 + c] = (v.clamp(0.0, 255.0) * a) as u8;
            }
            data[i * 4 + 3] = mask[i];
        }
    }
}
