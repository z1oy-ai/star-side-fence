//! Список игр для «умной» мини-группы Steam.
use crate::items::{Item, Kind};

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
}

/// Пункты меню: без скрытых.
pub fn items(list: &[Entry], hidden: &[String]) -> Vec<Item> {
    list.iter()
        .filter(|e| !hidden.contains(&e.id))
        .map(|e| {
            let mut item = Item::new(Kind::Link, format!("steam://rungameid/{}", e.id));
            item.name = e.name.clone();
            item.icon = "glyph:9".into();
            item
        })
        .collect()
}

/// Значение ключа из строки вида `"ключ"  "значение"` (файлы Steam).
pub fn vdf(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split('"').collect();
            (p.len() >= 4 && p[1].eq_ignore_ascii_case(key)).then(|| p[3].replace("\\\\", "\\"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_files() {
        assert_eq!(vdf("\t\"path\"\t\t\"D:\\\\Games\"\n", "path"), ["D:\\Games"]);
    }
}
