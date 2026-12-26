#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod config;
mod draw;
mod folder_ui;
mod items;
mod ui;
#[cfg(windows)]
mod folder;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::run();
}

/// Не на Windows: рисует картинки для README из того же кода, что и панель.
#[cfg(not(windows))]
fn main() {
    use config::Anim;
    use tiny_skia::*;

    const S: f32 = 1.5;
    let (pw, ph) = draw::size(S, 5, 74.0);

    let frame = |t: f32, dark: bool, anim: Anim, hv: Option<usize>| {
        let mut hover = [0.0; draw::MAX];
        if let Some(i) = hv {
            hover[i] = 1.0;
        }
        let faces: Vec<draw::Face> = (0..draw::BUILTIN).map(draw::Face::Glyph).collect();
        draw::render(S, &draw::Frame { faces: &faces, t, anim, dark, spin: true, zoom: 0.14, step: 74.0, opacity: 1.0, hover, pressed: None })
    };
    let canvas = |w: u32, h: u32| {
        let mut bg = Pixmap::new(w, h).unwrap();
        let stop = |at, r, g, b| GradientStop::new(at, Color::from_rgba8(r, g, b, 255));
        let mut paint = Paint::default();
        paint.shader = LinearGradient::new(
            Point::from_xy(0.0, 0.0),
            Point::from_xy(w as f32 * 0.35, h as f32),
            vec![stop(0.0, 196, 188, 200), stop(0.45, 74, 76, 150), stop(0.72, 40, 32, 120), stop(1.0, 200, 66, 56)],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        bg.fill_rect(Rect::from_xywh(0.0, 0.0, w as f32, h as f32).unwrap(), &paint, Transform::identity(), None);
        bg
    };
    let put = |bg: &mut Pixmap, p: &Pixmap, x: i32, y: i32| {
        bg.draw_pixmap(x, y, p.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    };

    let (w, h) = (1100, ph + 60);
    let mut banner = canvas(w, h);
    let frames = [
        frame(0.0, false, Anim::Smooth, None),
        frame(0.5, false, Anim::Smooth, None),
        frame(1.0, false, Anim::Smooth, Some(3)),
        frame(1.0, true, Anim::Smooth, Some(3)),
    ];
    let gap = (w - pw * 4) / 5;
    for (n, f) in frames.iter().enumerate() {
        put(&mut banner, f, (gap + n as u32 * (pw + gap)) as i32, 30);
    }
    banner.save_png("docs/banner.png").unwrap();

    // кадры для GIF: открытие и закрытие в обеих темах
    for n in 0..72 {
        let t = match n {
            0..=7 => 0.0,
            8..=31 => (n - 7) as f32 / 24.0,
            32..=51 => 1.0,
            _ => 1.0 - (n - 51) as f32 / 20.0,
        };
        let mut bg = canvas(pw * 2 + 90, ph + 40);
        put(&mut bg, &frame(t, false, Anim::Spring, None), 30, 20);
        put(&mut bg, &frame(t, true, Anim::Cascade, None), pw as i32 + 60, 20);
        bg.save_png(format!("target/frame{n:02}.png")).unwrap();
    }

    // окно настроек в обеих темах
    let font = |name: &str| {
        let data = std::fs::read(format!("/usr/share/fonts/truetype/{name}")).expect("font");
        ab_glyph::FontVec::try_from_vec(data).unwrap()
    };
    let fonts = ui::Fonts { regular: font("dejavu/DejaVuSans.ttf"), bold: font("dejavu/DejaVuSans-Bold.ttf") };
    let cfg = config::Config::default();
    for (dark, name, hv) in [(true, "settings-dark", Some(ui::Hit::Close)), (false, "settings-light", None)] {
        ui::render(ui::W, ui::H, 1.25, dark, &cfg, 0, &[], hv, &fonts).save_png(format!("docs/{name}.png")).unwrap();
    }

    // вкладка «Кнопки» и окошко папки — тоже для README
    let item = |kind, path: &str| items::Item { kind, path: path.into(), icon: String::new() };
    let mine = [
        item(items::Kind::Folder, "C:\\Users\\user\\Pictures\\Скриншоты"),
        item(items::Kind::Folder, "D:\\Игры"),
        item(items::Kind::File, "C:\\Program Files\\Steam\\steam.exe"),
    ];
    let app = config::Config { in_app: true, ..Default::default() };
    ui::render(ui::W, ui::H, 1.25, true, &app, 1, &mine, None, &fonts).save_png("docs/settings-buttons.png").unwrap();
    let entry = |name: &str, dir| folder_ui::Entry { name: name.into(), dir, icon: None };
    let list = [entry("Моды", true), entry("Скриншоты", true), entry("заметки.txt", false), entry("очень длинное название файла для проверки обрезки.docx", false)];
    folder_ui::render(1.25, true, &fonts, "Игры", true, &list, 0, folder_ui::Hit::Row(1)).save_png("docs/folder.png").unwrap();
}
