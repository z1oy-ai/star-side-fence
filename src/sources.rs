//! Списки для «умных» мини-групп: серверы Discord и игры Steam.
use crate::items::{Item, Kind};

pub const SOURCES: [(&str, &str); 2] = [("discord", "Серверы Discord"), ("steam", "Игры Steam")];

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub icon: String,
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= 24 && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn to_text(list: &[Entry]) -> String {
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    list.iter().map(|e| format!("{}\t{}\t{}\n", e.id, clean(&e.name), clean(&e.icon))).collect()
}

pub fn from_text(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let id = p.next().filter(|s| digits(s))?.to_string();
            let name = p.next()?.to_string();
            Some(Entry { id, name, icon: p.next().unwrap_or("").to_string() })
        })
        .collect()
}

/// Пункты меню: без скрытых.
pub fn items(source: &str, list: &[Entry], hidden: &[String]) -> Vec<Item> {
    list.iter()
        .filter(|e| !hidden.contains(&e.id))
        .map(|e| {
            let url = if source == "steam" {
                format!("steam://rungameid/{}", e.id)
            } else {
                format!("discord://-/channels/{}", e.id)
            };
            let mut item = Item::new(Kind::Link, url);
            item.name = e.name.clone();
            item.icon = e.icon.clone();
            if item.icon.is_empty() {
                item.icon = if source == "steam" { "glyph:9" } else { "glyph:3" }.into();
            }
            item
        })
        .collect()
}

/// Ответ Discord `/users/@me/guilds`: (id, название, хэш значка).
pub fn parse_guilds(json: &str) -> Option<Vec<(String, String, Option<String>)>> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let safe = |s: &str| !s.is_empty() && s.len() < 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    Some(
        value
            .as_array()?
            .iter()
            .filter_map(|g| {
                let id = g.get("id")?.as_str().filter(|s| digits(s))?.to_string();
                let name = g.get("name")?.as_str()?.to_string();
                let icon = g.get("icon").and_then(|i| i.as_str()).filter(|s| safe(s)).map(str::to_string);
                Some((id, name, icon))
            })
            .collect(),
    )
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

/// Токен из ответа Discord (`state=…&access_token=…`), только если `state` наш.
pub fn token(body: &str, state: &str) -> Option<String> {
    let get = |key: &str| {
        body.trim_start_matches('#').split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == key).map(|p| p.1)
    };
    if get("state") != Some(state) {
        return None;
    }
    let t = get("access_token")?;
    let ok = !t.is_empty() && t.len() < 200 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    ok.then(|| t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guilds() {
        let g = parse_guilds(r#"[{"id":"1","name":"A","icon":null},{"id":"2","name":"Б","icon":"a_f0"},{"id":"../x","name":"C"}]"#).unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[1].2.as_deref(), Some("a_f0"));
    }

    #[test]
    fn token_needs_state() {
        assert_eq!(token("token_type=Bearer&access_token=ab.c&state=7", "7").as_deref(), Some("ab.c"));
        assert_eq!(token("access_token=abc&state=8", "7"), None);
        assert_eq!(token("access_token=a\r\nb&state=7", "7"), None);
    }

    #[test]
    fn steam_files() {
        assert_eq!(vdf("\t\"path\"\t\t\"D:\\\\Games\"\n", "path"), ["D:\\Games"]);
    }
}
