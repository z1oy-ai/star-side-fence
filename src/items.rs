//! Свои кнопки панели. Хранятся в %APPDATA%\sidebar_items.txt: «вид<TAB>путь<TAB>значок».
pub const MAX_CUSTOM: usize = 8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Folder, File }

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub kind: Kind,
    pub path: String,
    pub icon: String, // пусто — значок по умолчанию
}

impl Item {
    pub fn name(&self) -> &str {
        let trimmed = self.path.trim_end_matches(['\\', '/']);
        trimmed.rsplit(['\\', '/']).next().filter(|s| !s.is_empty()).unwrap_or(&self.path)
    }
}

pub fn to_text(items: &[Item]) -> String {
    items
        .iter()
        .map(|i| format!("{}\t{}\t{}\n", if i.kind == Kind::Folder { "folder" } else { "file" }, i.path, i.icon))
        .collect()
}

pub fn from_text(text: &str) -> Vec<Item> {
    text.lines()
        .filter_map(|line| {
            let mut p = line.split('\t');
            let kind = match p.next()? {
                "folder" => Kind::Folder,
                "file" => Kind::File,
                _ => return None,
            };
            let path = p.next().filter(|s| !s.is_empty())?.to_string();
            Some(Item { kind, path, icon: p.next().unwrap_or("").to_string() })
        })
        .take(MAX_CUSTOM)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_names() {
        let v = vec![
            Item { kind: Kind::Folder, path: "C:\\Игры\\".into(), icon: String::new() },
            Item { kind: Kind::File, path: "C:\\a b\\x.exe".into(), icon: "C:\\i.png".into() },
        ];
        assert_eq!(from_text(&to_text(&v)), v);
        assert_eq!(v[0].name(), "Игры");
        assert_eq!(v[1].name(), "x.exe");
    }
}
