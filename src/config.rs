//! Настройки: хранятся в %APPDATA%\sidebar_settings.txt строками «ключ=значение».
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Theme { Dark, Light, System }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anim { Smooth, Spring, Cascade, Off }

pub const THEMES: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::System];
pub const ANIMS: [Anim; 4] = [Anim::Smooth, Anim::Spring, Anim::Cascade, Anim::Off];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slider { Speed, Size, Spacing, Opacity, Zoom, Round }

pub const SLIDERS: [Slider; 6] = [Slider::Speed, Slider::Size, Slider::Spacing, Slider::Opacity, Slider::Zoom, Slider::Round];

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
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    pub theme: Theme,
    pub anim: Anim,
    pub spin: bool,
    pub dock: bool,   // стиль «у края экрана»
    pub round: f32,   // скругление, %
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
            spin: true,
            in_app: false,
            dock: false,
            round: 100.0,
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
        }
    }

    pub fn to_text(&self) -> String {
        let theme = THEMES.iter().position(|x| *x == self.theme).unwrap_or(2);
        let anim = ANIMS.iter().position(|x| *x == self.anim).unwrap_or(0);
        let mut out = format!(
            "theme={theme}\nanim={anim}\nspin={}\nin_app={}\ndock={}\n",
            self.spin as u8, self.in_app as u8, self.dock as u8
        );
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
                "spin" => c.spin = v != 0.0,
                "in_app" => c.in_app = v != 0.0,
                "dock" => c.dock = v != 0.0,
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
