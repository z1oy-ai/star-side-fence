//! Настройки: хранятся в %APPDATA%\sidebar_settings.txt строками «ключ=значение».
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Theme { Dark, Light, System }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anim { Smooth, Spring, Cascade, Off, Bounce, Elastic, Side }

pub const THEMES: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::System];
pub const ANIMS: [Anim; 7] = [Anim::Smooth, Anim::Spring, Anim::Cascade, Anim::Off, Anim::Bounce, Anim::Elastic, Anim::Side];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slider { Speed, Size, Spacing, Opacity, Zoom, Round, Blur, Tint, Refract, Magnet }

pub const LOOK: [Slider; 6] = [Slider::Speed, Slider::Size, Slider::Spacing, Slider::Opacity, Slider::Zoom, Slider::Round];
pub const EFFECTS: [Slider; 4] = [Slider::Blur, Slider::Tint, Slider::Refract, Slider::Magnet];
pub const SLIDERS: [Slider; 10] = [
    Slider::Speed, Slider::Size, Slider::Spacing, Slider::Opacity, Slider::Zoom, Slider::Round,
    Slider::Blur, Slider::Tint, Slider::Refract, Slider::Magnet,
];

impl Slider {
    /// (минимум, максимум, шаг)
    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Slider::Speed => (0.5, 5.0, 0.1),
            Slider::Size => (70.0, 160.0, 5.0),
            Slider::Spacing => (62.0, 100.0, 1.0),
            Slider::Opacity => (40.0, 100.0, 5.0),
            Slider::Zoom => (0.0, 30.0, 1.0),
            Slider::Round => (0.0, 100.0, 5.0),
            Slider::Blur | Slider::Tint | Slider::Refract | Slider::Magnet => (0.0, 100.0, 5.0),
        }
    }

    pub fn snap(self, v: f32) -> f32 {
        let (min, max, step) = self.range();
        (min + ((v - min) / step).round() * step).clamp(min, max)
    }

    fn key(self) -> &'static str {
        match self {
            Slider::Speed => "speed",
            Slider::Size => "size",
            Slider::Spacing => "spacing",
            Slider::Opacity => "opacity",
            Slider::Zoom => "zoom",
            Slider::Round => "round",
            Slider::Blur => "blur",
            Slider::Tint => "tint",
            Slider::Refract => "refract",
            Slider::Magnet => "magnet",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    pub theme: Theme,
    pub anim: Anim,
    pub star_anim: usize, // звезда при открытии: нет, вращение, пульс, прыжок, качание, переворот
    pub star_idle: usize, // в покое: нет, дыхание, вращение, мерцание
    pub notify: bool,     // показывать уведомления Windows
    pub news: bool,       // скидки и новости при запуске
    pub dock: bool,   // стиль «у края экрана»
    pub tall: bool,   // у края и во всю высоту
    pub length: f32,  // высота такой панели, % экрана
    pub round: f32,   // скругление, %
    pub glass: usize, // 0 градиент, 1 матовое, 2 прозрачное, 3 размытие
    pub blur: f32,
    pub tint: f32,
    pub refract: f32,
    pub magnet: f32,  // насколько панель тянется к курсору, %
    pub hide: usize,  // прятаться: 0 никогда, 1 полный экран, 2 ещё и когда перекрыта
    pub in_app: bool, // открывать папки окошком приложения
    pub speed: f32,   // множитель, 1.0 — обычная
    pub size: f32,    // %
    pub spacing: f32, // расстояние между кнопками
    pub opacity: f32, // %
    pub zoom: f32,    // % увеличения значка под курсором
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: Theme::System,
            anim: Anim::Smooth,
            star_anim: 1,
            star_idle: 0,
            notify: true,
            news: true,
            hide: 2,
            in_app: false,
            dock: false,
            tall: false,
            length: 100.0,
            round: 100.0,
            glass: 0,
            blur: 50.0,
            tint: 30.0,
            refract: 60.0,
            magnet: 40.0,
            speed: 1.0,
            size: 100.0,
            spacing: 74.0,
            opacity: 100.0,
            zoom: 14.0,
        }
    }
}

impl Config {
    /// Длительность раскрытия в секундах.
    pub fn duration(&self) -> f32 {
        0.55 / self.speed
    }

    pub fn get(&self, s: Slider) -> f32 {
        match s {
            Slider::Speed => self.speed,
            Slider::Size => self.size,
            Slider::Spacing => self.spacing,
            Slider::Opacity => self.opacity,
            Slider::Zoom => self.zoom,
            Slider::Round => self.round,
            Slider::Blur => self.blur,
            Slider::Tint => self.tint,
            Slider::Refract => self.refract,
            Slider::Magnet => self.magnet,
        }
    }

    pub fn set(&mut self, s: Slider, v: f32) {
        let v = s.snap(v);
        match s {
            Slider::Speed => self.speed = v,
            Slider::Size => self.size = v,
            Slider::Spacing => self.spacing = v,
            Slider::Opacity => self.opacity = v,
            Slider::Zoom => self.zoom = v,
            Slider::Round => self.round = v,
            Slider::Blur => self.blur = v,
            Slider::Tint => self.tint = v,
            Slider::Refract => self.refract = v,
            Slider::Magnet => self.magnet = v,
        }
    }

    pub fn to_text(&self) -> String {
        let theme = THEMES.iter().position(|x| *x == self.theme).unwrap_or(2);
        let anim = ANIMS.iter().position(|x| *x == self.anim).unwrap_or(0);
        let mut out = format!(
            "theme={theme}\nanim={anim}\nstar_anim={}\nstar_idle={}\nin_app={}\ndock={}\n",
            self.star_anim, self.star_idle, self.in_app as u8, self.dock as u8
        );
        out += &format!("tall={}\nlength={}\n", self.tall as u8, self.length);
        out += &format!("glass={}\ncover={}\nnotify={}\nnews={}\n", self.glass, self.hide, self.notify as u8, self.news as u8);
        for s in SLIDERS {
            out += &format!("{}={}\n", s.key(), self.get(s));
        }
        out
    }

    pub fn from_text(text: &str) -> Self {
        let mut c = Config::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let Ok(v) = value.trim().parse::<f32>() else { continue };
            if !v.is_finite() {
                continue;
            }
            match key {
                "theme" => c.theme = *THEMES.get(v as usize).unwrap_or(&c.theme),
                "anim" => c.anim = *ANIMS.get(v as usize).unwrap_or(&c.anim),
                // старая настройка «звезда крутится»
                "spin" if v == 0.0 => c.star_anim = 0,
                "star_anim" => c.star_anim = (v as usize).min(5),
                "star_idle" => c.star_idle = (v as usize).min(3),
                "in_app" => c.in_app = v != 0.0,
                "notify" => c.notify = v != 0.0,
                "news" => c.news = v != 0.0,
                "cover" => c.hide = (v as usize).min(2),
                "dock" => c.dock = v != 0.0,
                "tall" => c.tall = v != 0.0,
                "length" => c.length = v.clamp(35.0, 100.0),
                "glass" => c.glass = (v as usize).min(3),
                _ => {
                    if let Some(s) = SLIDERS.into_iter().find(|s| s.key() == key) {
                        c.set(s, v);
                    }
                }
            }
        }
        c
    }
}
