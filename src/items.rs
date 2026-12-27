//! Кнопки панели и мини-группы. Хранятся в %APPDATA%\sidebar_items.txt,
//! строка: «уровень<TAB>вид<TAB>путь<TAB>значок<TAB>имя<TAB>стиль».
pub const MAX_ITEMS: usize = 12; // кнопок на панели (не считая звезды)
pub const MAX_GROUP: usize = 8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Folder, File, Link, Builtin, Group, Action }

const KINDS: [(Kind, &str); 6] = [
    (Kind::Action, "action"),
    (Kind::Folder, "folder"),
    (Kind::File, "file"),
    (Kind::Link, "link"),
    (Kind::Builtin, "builtin"),
    (Kind::Group, "group"),
];

/// Встроенные действия: номер значка и название.
pub const BUILTINS: [(usize, &str); 4] = [(1, "Календарь"), (2, "Discord"), (3, "Проводник"), (4, "Диспетчер")];

/// Личное оформление и поведение мини-группы. `None` — как решает стиль.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub hover: bool,            // открывать наведением, а не нажатием
    pub bg: Option<[u8; 3]>,
    pub accent: Option<[u8; 3]>,
    pub round: Option<u8>,      // %
    pub opacity: Option<u8>,    // %
    pub anim: u8,               // как появляется меню
}

impl Look {
    fn to_text(self) -> String {
        let hex = |c: [u8; 3]| format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        let parts = [
            self.hover.then(|| "h=1".to_string()),
            self.bg.map(|c| format!("bg={}", hex(c))),
            self.accent.map(|c| format!("ac={}", hex(c))),
            self.round.map(|v| format!("r={v}")),
            self.opacity.map(|v| format!("o={v}")),
            (self.anim > 0).then(|| format!("a={}", self.anim)),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join(";")
    }

    fn from_text(text: &str) -> Look {
        let colour = |v: &str| {
            let n = u32::from_str_radix(v, 16).ok().filter(|_| v.len() == 6)?;
            Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
        };
        let mut look = Look::default();
        for (key, v) in text.split(';').filter_map(|p| p.split_once('=')) {
            match key {
                "h" => look.hover = v == "1",
                "bg" => look.bg = colour(v),
                "ac" => look.accent = colour(v),
                "r" => look.round = v.parse().ok().map(|n: u8| n.min(100)),
                "a" => look.anim = v.parse().ok().map_or(0, |n: u8| n.min(4)),
                "o" => look.opacity = v.parse().ok().map(|n: u8| n.clamp(30, 100)),
                _ => {}
            }
        }
        look
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub kind: Kind,
    pub path: String, // путь, адрес или номер встроенного действия
    pub icon: String, // пусто, «glyph:N» или путь к картинке
    pub name: String, // пусто — по пути
    pub style: usize, // стиль меню мини-группы
    pub children: Vec<Item>,
    pub look: Look,
}

impl Item {
    pub fn new(kind: Kind, path: impl Into<String>) -> Self {
        Item { kind, path: path.into(), icon: String::new(), name: String::new(), style: 0, children: Vec::new(), look: Look::default() }
    }

    /// Номер встроенного действия (1..=4).
    pub fn builtin(&self) -> Option<usize> {
        (self.kind == Kind::Builtin)
            .then(|| self.path.parse().ok())
            .flatten()
            .filter(|n| BUILTINS.iter().any(|b| b.0 == *n))
    }

    pub fn glyph(&self) -> Option<usize> {
        self.icon.strip_prefix("glyph:")?.parse().ok()
    }

    pub fn title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        if let Some(n) = self.builtin() {
            return BUILTINS[n - 1].1.to_string();
        }
        match self.kind {
            Kind::Action => crate::actions::find(&self.path).map_or("Действие", |a| a.1).to_string(),
            Kind::Group => "Группа".to_string(),
            Kind::Link => {
                let host = self.path.split("://").nth(1).unwrap_or(&self.path).split('/').next().unwrap_or("");
                host.trim_start_matches("www.").to_string()
            }
            _ => {
                let t = self.path.trim_end_matches(['\\', '/']);
                let last = t.rsplit(['\\', '/']).next().filter(|s| !s.is_empty()).unwrap_or(&self.path);
                let stem = last.rfind('.').filter(|&p| p > 0 && self.kind == Kind::File);
                stem.map_or(last, |p| &last[..p]).to_string()
            }
        }
    }
}

pub fn defaults() -> Vec<Item> {
    BUILTINS.iter().map(|b| Item::new(Kind::Builtin, b.0.to_string())).collect()
}

fn line(out: &mut String, level: usize, i: &Item) {
    let kind = KINDS.iter().find(|k| k.0 == i.kind).map_or("file", |k| k.1);
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    *out += &format!("{level}\t{kind}\t{}\t{}\t{}\t{}\t{}\n", clean(&i.path), clean(&i.icon), clean(&i.name), i.style, i.look.to_text());
}

pub fn to_text(items: &[Item]) -> String {
    let mut out = String::from("v2\n");
    for i in items {
        line(&mut out, 0, i);
        for c in &i.children {
            line(&mut out, 1, c);
        }
    }
    out
}

fn kind_of(s: &str) -> Option<Kind> {
    KINDS.iter().find(|k| k.1 == s).map(|k| k.0)
}

pub fn from_text(text: &str) -> Vec<Item> {
    let mut lines = text.lines();
    let first = lines.next();
    if first != Some("v2") {
        // старый формат «вид, путь, значок»: встроенные кнопки шли перед своими
        let mut list = defaults();
        for l in text.lines() {
            let mut p = l.split('\t');
            let (Some(kind), Some(path)) = (p.next().and_then(kind_of), p.next()) else { continue };
            let mut item = Item::new(kind, path);
            item.icon = p.next().unwrap_or("").into();
            list.push(item);
        }
        list.truncate(MAX_ITEMS);
        return list;
    }
    let mut list: Vec<Item> = Vec::new();
    for l in lines {
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() < 6 {
            continue;
        }
        let Some(kind) = kind_of(p[1]) else { continue };
        let mut item = Item::new(kind, p[2]);
        item.icon = p[3].into();
        item.name = p[4].into();
        item.style = p[5].parse().unwrap_or(0).min(4);
        item.look = Look::from_text(p.get(6).copied().unwrap_or(""));
        // раньше свои цвета накладывались на любой стиль — теперь у них свой
        if item.look.bg.is_some() || item.look.accent.is_some() {
            item.style = 4;
        }
        // меню серверов убрано: на его месте остаётся обычная кнопка Discord
        if item.kind == Kind::Group && item.path == "discord" {
            item = Item::new(Kind::Builtin, "2");
        }
        if p[0] == "0" {
            if list.len() < MAX_ITEMS {
                list.push(item);
            }
        } else if let Some(g) = list.last_mut().filter(|g| g.kind == Kind::Group) {
            if kind != Kind::Group && g.children.len() < MAX_GROUP {
                g.children.push(item);
            }
        }
    }
    list
}

/// Переставляет элемент `from` на место `to`.
pub fn shift(list: &mut Vec<Item>, from: usize, to: usize) {
    if from < list.len() && to < list.len() && from != to {
        let item = list.remove(from);
        list.insert(to, item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut g = Item::new(Kind::Group, "");
        g.name = "Игры".into();
        g.style = 4;
        g.look = Look { hover: true, bg: Some([1, 2, 255]), accent: None, round: Some(40), opacity: Some(80), anim: 2 };
        g.children.push(Item::new(Kind::Link, "https://www.youtube.com/x"));
        let mut v = defaults();
        v.push(g);
        v.push(Item::new(Kind::Group, "steam"));
        v.push(Item::new(Kind::Action, "lock"));
        assert_eq!(from_text(&to_text(&v)), v);
        assert_eq!(v[4].children[0].title(), "youtube.com");
    }

    #[test]
    fn old_format_keeps_builtins() {
        let v = from_text("file\tC:\\a b\\x.exe\t\n");
        assert_eq!(v.len(), 5);
        assert_eq!(v[4].title(), "x");
    }

    #[test]
    fn discord_menu_becomes_button() {
        let v = from_text(&to_text(&[Item::new(Kind::Group, "discord")]));
        assert_eq!(v[0].builtin(), Some(2));
    }

    #[test]
    fn reorder() {
        let mut v = defaults();
        shift(&mut v, 0, 2);
        let order: Vec<_> = v.iter().map(|i| i.builtin().unwrap()).collect();
        assert_eq!(order, [2, 3, 1, 4]);
    }
}
