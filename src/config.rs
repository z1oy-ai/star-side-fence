//! Настройки: хранятся в %APPDATA%\sidebar_settings.txt
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Theme { Dark, Light, System }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anim { Smooth, Spring, Cascade, Off }

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    pub theme: Theme,
    pub anim: Anim,
    pub speed: usize, // 0 медленно, 1 обычно, 2 быстро
    pub spin: bool,
    pub zoom: bool,
}

pub const THEMES: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::System];
pub const ANIMS: [Anim; 4] = [Anim::Smooth, Anim::Spring, Anim::Cascade, Anim::Off];

impl Default for Config {
    fn default() -> Self {
        Config { theme: Theme::System, anim: Anim::Smooth, speed: 1, spin: true, zoom: true }
    }
}

impl Config {
    /// Длительность раскрытия в секундах.
    pub fn duration(&self) -> f32 {
        [0.9, 0.55, 0.3][self.speed.min(2)]
    }

    pub fn to_text(&self) -> String {
        let t = THEMES.iter().position(|x| *x == self.theme).unwrap_or(2);
        let a = ANIMS.iter().position(|x| *x == self.anim).unwrap_or(0);
        format!("{t} {a} {} {} {}", self.speed, self.spin as u8, self.zoom as u8)
    }

    pub fn from_text(text: &str) -> Self {
        let v: Vec<usize> = text.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        let d = Config::default();
        if v.len() < 5 {
            return d;
        }
        Config {
            theme: *THEMES.get(v[0]).unwrap_or(&d.theme),
            anim: *ANIMS.get(v[1]).unwrap_or(&d.anim),
            speed: v[2].min(2),
            spin: v[3] != 0,
            zoom: v[4] != 0,
        }
    }
}
