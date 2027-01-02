#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod config;
mod actions;
#[cfg_attr(not(windows), allow(dead_code))]
mod auth;
mod draw;
mod glass;
#[cfg(not(windows))]
mod appicon;
mod update;
mod pack;
mod sources;
mod hide;
mod feed;
mod feed_ui;
mod folder_ui;
mod glyphs;
mod group_ui;
mod items;
mod ui;
#[cfg(windows)]
mod claude;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod folder;
#[cfg(windows)]
mod group;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod tip;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod pacer;
#[cfg(windows)]
mod notify;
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
        let faces: Vec<draw::Face> = (0..5).map(draw::Face::Glyph).collect();
        draw::render(S, &draw::Frame { glass: None, drop: None, round: 1.0, dock: None, faces: &faces, t, anim, dark, star_anim: 1, star_idle: 0, phase: 0.0, badge: false, zoom: 0.14, step: 74.0, opacity: 1.0, hover, pressed: None })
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

    // панель во всю высоту: две кнопки внизу
    {
        draw::layout(760.0, 1 << 4 | 1 << 5);
        let faces: Vec<draw::Face> = vec![draw::Face::Glyph(0), draw::Face::Glyph(1), draw::Face::Glyph(2), draw::Face::Glyph(3), draw::Face::Line(4), draw::Face::Line(7)];
        let pm = draw::render(S, &draw::Frame { glass: None, drop: None, round: 0.6, dock: Some(true), faces: &faces, t: 1.0, anim: Anim::Smooth, dark: true, star_anim: 1, star_idle: 0, phase: 0.0, badge: false, zoom: 0.14, step: 74.0, opacity: 1.0, hover: [0.0; draw::MAX], pressed: None });
        let mut bg = canvas(pm.width() + 200, pm.height());
        put(&mut bg, &pm, -(draw::PAD * S) as i32, 0);
        bg.save_png("docs/tall.png").unwrap();
        draw::layout(0.0, 0);
    }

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
    let link = |name: &str, glyph: usize| {
        let mut i = items::Item::new(items::Kind::Link, "https://example.com");
        i.name = name.into();
        i.icon = format!("glyph:{glyph}");
        i
    };
    let mut group = items::Item::new(items::Kind::Group, "");
    group.name = "Мои сайты".into();
    group.icon = "glyph:6".into();
    group.children = vec![link("Главная", 0), link("Поиск", 1), link("Чаты", 3), link("Профиль", 4)];
    let mut list = items::defaults();
    list.push(group);
    list.push(items::Item::new(items::Kind::Folder, "D:\\Игры"));

    let shot = |name: &str, dark: bool, tab: usize, view: ui::View, hv: Option<ui::Hit>| {
        let st = ui::State { tab, view, scroll: 0, items: &list, editing: None, drag: None, picked: 0, colour: None, star: "", appear: 1.0 };
        ui::render(ui::W, ui::H, 1.25, dark, &cfg, &st, &[], hv, &fonts).save_png(format!("docs/{name}.png")).unwrap();
    };
    shot("settings-dark", true, 0, ui::View::Main, Some(ui::Hit::Close));
    shot("settings-light", false, 0, ui::View::Main, None);
    shot("settings-buttons", true, 1, ui::View::Main, Some(ui::Hit::Edit(4)));
    shot("settings-group", false, 1, ui::View::Group(4), None);
    shot("settings-menus", true, 3, ui::View::Main, None);
    shot("settings-star", true, 5, ui::View::Main, None);
    {
        let mut own = list.clone();
        own[4].style = group_ui::OWN;
        own[4].look.bg = Some([28, 40, 70]);
        own[4].look.accent = Some([240, 150, 40]);
        for (name, colour, dark) in [("settings-own", None, false), ("settings-colour", Some((true, ui::rgb_to_hsv([240, 150, 40]))), true)] {
            let st = ui::State { tab: 3, view: ui::View::Main, scroll: 0, items: &own, editing: None, drag: None, picked: 0, colour, star: "", appear: 1.0 };
            ui::render(ui::W, ui::H, 1.25, dark, &cfg, &st, &[], None, &fonts).save_png(format!("docs/{name}.png")).unwrap();
        }
    }
    shot("settings-icons", true, 1, ui::View::Picker((None, 4)), Some(ui::Hit::Glyph(6)));

    // карточки и окно новостей
    let card = |source: &str, title: &str, body: &str| feed::Card { source: source.into(), title: title.into(), body: body.into(), link: String::new(), image: if source == "Скидки Steam" { "demo".into() } else { String::new() } };
    let notes = [
        card("Discord", "Артём", "Заходи в голосовой, начинаем катку через пять минут"),
        card("Скидки Steam", "Cyberpunk 2077 — −65%", "Ещё скидки: Hades, Terraria"),
        card("Новости игр", "Свежие новости", "Здесь будет самый новый заголовок про игры"),
    ];
    // вместо настоящей обложки в примере — цветной прямоугольник
    let mut demo = Pixmap::new(231, 87).unwrap();
    demo.fill(Color::from_rgba8(70, 96, 150, 255));
    draw::fill(&mut demo, &draw::circle(170.0, 40.0, 34.0), &draw::solid(236, 150, 80, 255), Transform::identity());
    draw::fill(&mut demo, &draw::circle(60.0, 70.0, 44.0), &draw::solid(60, 180, 160, 255), Transform::identity());
    let images: feed_ui::Images = [("demo".to_string(), demo)].into();
    let cards: Vec<(&feed::Card, f32)> = notes.iter().zip([0.8, 0.55, 0.3]).collect();
    feed_ui::toasts(1.5, true, &fonts, &cards, &images, None).save_png("docs/toasts.png").unwrap();
    let deals = [
        card("Скидки Steam", "Пример игры", "−75%  ·  $9.99 вместо $39.99"),
        card("Скидки Steam", "Ещё одна игра", "−60%  ·  $7.99 вместо $19.99"),
        card("Скидки Steam", "Третья игра", "−50%  ·  $14.99 вместо $29.99"),
    ];
    feed_ui::center(1.25, true, &fonts, 1, &deals, 0, Some(feed_ui::Hit::Row(0)), false, &images).save_png("docs/feed.png").unwrap();

    // три цвета мини-группы
    let cells = || -> Vec<group_ui::Cell> {
        [("Главная", 0), ("Поиск", 1), ("Создать", 2), ("Чаты", 3), ("Сохранённое", 19)]
            .iter()
            .map(|&(l, g)| group_ui::Cell { picture: group_ui::Picture::Glyph(g), label: l.into() })
            .collect()
    };
    let menus: Vec<Pixmap> = (0..3)
        .map(|style| group_ui::render(1.5, 1.0, style, &fonts, &group_ui::Picture::Glyph(6), &cells(), (0.0, 1.0), 1.0, false, None, (false, false), &items::Look::default()))
        .collect();
    let (mw, mh) = (menus[0].width(), menus[0].height());
    let mut all = Pixmap::new(mw + 60, mh * 3 + 60).unwrap();
    all.fill(Color::from_rgba8(251, 236, 240, 255));
    for (i, m) in menus.iter().enumerate() {
        all.draw_pixmap(30, 30 + (i as u32 * mh) as i32, m.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    all.save_png("docs/groups.png").unwrap();

    // три стекла поверх пёстрого фона
    let (gw, gh) = (900u32, 560u32);
    let mut scene = canvas(gw, gh);
    for i in 0..40u32 {
        let col = [[236, 120, 70], [70, 190, 170], [245, 205, 90], [150, 100, 230], [235, 235, 240]][(i % 5) as usize];
        let (cx, cy) = (((i * 197) % gw) as f32, ((i * 131) % gh) as f32);
        draw::fill(&mut scene, &draw::circle(cx, cy, 14.0 + (i % 6) as f32 * 9.0), &draw::solid(col[0], col[1], col[2], 220), Transform::identity());
    }
    for i in 0..30 {
        draw::fill(&mut scene, &draw::rrect(i as f32 * 31.0, 0.0, 6.0, gh as f32, 3.0), &draw::solid(20, 20, 40, 130), Transform::identity());
    }
    let mut shot = scene.clone();
    let faces: Vec<draw::Face> = (0..5).map(draw::Face::Glyph).collect();
    for (n, material) in [1usize, 2, 3].into_iter().enumerate() {
        let (pw, ph) = draw::size(1.5, 5, 74.0);
        let x = 110 + n as i32 * 270;
        let y = (gh as i32 - ph as i32) / 2 + 10;
        let mut back = Pixmap::new(pw, ph).unwrap();
        back.draw_pixmap(-x, -y, scene.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        let g = glass::Glass { material, blur: 0.5, tint: 0.3, refract: 0.8, dark: true };
        let mut hover = [0.0; draw::MAX];
        hover[2] = 1.0;
        let (_, cy) = draw::center(2, 74.0);
        let drop = draw::Drop { x: draw::PAD + draw::W / 2.0, y: cy + 8.0, stretch: 12.0, alpha: 1.0 };
        let f = draw::Frame { glass: Some((g, &back)), drop: Some(drop), round: 1.0, dock: None, faces: &faces, t: 1.0, anim: Anim::Smooth, dark: true, star_anim: 1, star_idle: 0, phase: 0.0, badge: false, zoom: 0.14, step: 74.0, opacity: 1.0, hover, pressed: None };
        shot.draw_pixmap(x, y, draw::render(1.5, &f).as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    shot.save_png("docs/glass.png").unwrap();
    shot_fx(&list, &fonts);
    icon_sheet();
    std::fs::write("assets/app.ico", appicon::ico()).unwrap();
    appicon::draw(256).save_png("docs/app-icon.png").unwrap();

    // панель у края экрана: тёмная и светлая, со скруглением и без
    let faces: Vec<draw::Face> = (0..5).map(draw::Face::Glyph).collect();
    let (dw, dh) = draw::size(1.5, 5, 74.0);
    let mut dock = Pixmap::new(760, dh + 40).unwrap();
    dock.fill(Color::from_rgba8(92, 170, 205, 255));
    let edge = ((draw::PAD + draw::W) * 1.5) as i32;
    let pad = (draw::PAD * 1.5) as i32;
    let shots = [(Some(true), true, 1.0, -pad), (None, false, 0.45, 230), (None, true, 0.0, 430), (Some(false), false, 1.0, 760 - edge)];
    for (side, dark, round, x) in shots {
        let mut hover = [0.0; draw::MAX];
        hover[2] = 1.0;
        let f = draw::Frame { glass: None, drop: None, round, dock: side, faces: &faces, t: 1.0, anim: Anim::Smooth, dark, star_anim: 1, star_idle: 0, phase: 0.0, badge: false, zoom: 0.14, step: 74.0, opacity: 1.0, hover, pressed: None };
        dock.draw_pixmap(x, 20, draw::render(1.5, &f).as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    let tip = group_ui::tooltip(1.5, &fonts, true, "Discord", true);
    let (_, cy) = draw::center(2, 74.0);
    dock.draw_pixmap(edge - pad + 8, 20 + (cy * 1.5) as i32 - tip.height() as i32 / 2, tip.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let _ = dw;
    dock.save_png("docs/dock.png").unwrap();
    let entry = |name: &str, dir| folder_ui::Entry { name: name.into(), dir, icon: None };
    let list = [entry("Моды", true), entry("Скриншоты", true), entry("заметки.txt", false), entry("очень длинное название файла для проверки обрезки.docx", false)];
    folder_ui::render(1.25, true, &fonts, "Игры", true, &list, 0, folder_ui::Hit::Row(1)).save_png("docs/folder.png").unwrap();
}

/// Вкладки «Стекло» и «Поведение».
#[cfg(not(windows))]
fn shot_fx(list: &[items::Item], fonts: &ui::Fonts) {
    let cfg = config::Config { glass: 2, ..Default::default() };
    for (name, tab, view) in [("settings-glass", 2, ui::View::Main), ("settings-behaviour", 4, ui::View::Main)] {
        let st = ui::State { tab, view, scroll: 0, items: list, editing: None, drag: None, picked: 0, colour: None, star: "", appear: 1.0 };
        ui::render(ui::W, ui::H, 1.25, true, &cfg, &st, &[], None, fonts).save_png(format!("docs/{name}.png")).unwrap();
    }
}

/// Лист всех залитых значков — для проверки глазами и README.
#[cfg(not(windows))]
fn icon_sheet() {
    use tiny_skia::*;
    let n = glyphs::count() - glyphs::GLYPHS.len();
    let cols = 14;
    let mut sheet = Pixmap::new(cols as u32 * 60 + 20, n.div_ceil(cols) as u32 * 60 + 20).unwrap();
    sheet.fill(Color::from_rgba8(12, 12, 14, 255));
    for i in 0..n {
        let icon = glyphs::line_icon(glyphs::GLYPHS.len() + i, 36, [255; 3]);
        let (x, y) = (22 + (i % cols) as i32 * 60, 22 + (i / cols) as i32 * 60);
        sheet.draw_pixmap(x, y, icon.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    sheet.save_png("docs/icons.png").unwrap();
}
