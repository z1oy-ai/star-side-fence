//! Разбор скидок Steam, новостей игр и уведомлений Windows. Без обращения к системе.

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub source: String, // «Discord», «Скидки Steam» …
    pub title: String,
    pub body: String,
    pub link: String, // пусто — открыть список
    pub image: String, // адрес обложки
}

/// Скидки из store.steampowered.com/api/featuredcategories, самые большие первыми.
pub fn deals(json: &[u8]) -> Vec<Card> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(json) else { return Vec::new() };
    let mut list: Vec<(u64, u64, Card)> = Vec::new();
    for i in v["specials"]["items"].as_array().into_iter().flatten() {
        let (Some(id), Some(name), Some(off)) = (i["id"].as_u64(), i["name"].as_str(), i["discount_percent"].as_u64()) else {
            continue;
        };
        if off == 0 || list.iter().any(|d| d.1 == id) {
            continue;
        }
        let money = |k: &str| i[k].as_u64().map(|c| price(c, i["currency"].as_str().unwrap_or("")));
        let body = match (money("original_price"), money("final_price")) {
            (Some(old), Some(new)) => format!("−{off}%  ·  {new} вместо {old}"),
            _ => format!("−{off}%"),
        };
        let link = format!("https://store.steampowered.com/app/{id}/");
        list.push((off, id, Card { source: "Скидки Steam".into(), title: name.into(), body, link, image: cover(&i["small_capsule_image"]) }));
    }
    list.sort_by_key(|d| std::cmp::Reverse(d.0));
    list.into_iter().map(|d| d.2).collect()
}

/// Обложки берём только с серверов картинок Steam.
fn cover(v: &serde_json::Value) -> String {
    let url = v.as_str().unwrap_or("");
    let ok = image_address(url).is_some_and(|(host, _)| host.ends_with(".steamstatic.com"));
    if ok { url.into() } else { String::new() }
}

/// Разбирает «https://host/path».
pub fn image_address(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let at = rest.find('/')?;
    Some(rest.split_at(at))
}

/// JPEG в RGBA: (ширина, высота, пиксели).
pub fn jpeg(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    use zune_jpeg::zune_core::{colorspace::ColorSpace, options::DecoderOptions};
    let options = DecoderOptions::default().set_max_width(1024).set_max_height(1024).jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(data, options);
    let pixels = decoder.decode().ok()?;
    let info = decoder.info()?;
    Some((info.width as u32, info.height as u32, pixels))
}

fn price(cents: u64, currency: &str) -> String {
    let n = if cents % 100 == 0 { format!("{}", cents / 100) } else { format!("{}.{:02}", cents / 100, cents % 100) };
    match currency {
        "USD" => format!("${n}"),
        "EUR" => format!("{n} €"),
        "RUB" => format!("{n} ₽"),
        "" => n,
        other => format!("{n} {other}"),
    }
}

/// Содержимое первого тега `name` внутри `xml`.
fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let start = xml.find(&format!("<{name}>")).map(|p| p + name.len() + 2).or_else(|| {
        let p = xml.find(&format!("<{name} "))?;
        Some(p + xml[p..].find('>')? + 1)
    })?;
    let end = xml[start..].find(&format!("</{name}>"))?;
    Some(&xml[start..start + end])
}

fn plain(text: &str) -> String {
    let t = text.trim();
    let t = t.strip_prefix("<![CDATA[").and_then(|t| t.strip_suffix("]]>")).unwrap_or(t);
    let t = t.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'");
    t.replace("&#39;", "'").replace("&amp;", "&").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Новости из RSS.
pub fn news(xml: &str) -> Vec<Card> {
    xml.split("<item")
        .skip(1)
        .filter_map(|item| {
            let title = plain(tag(item, "title")?);
            let link = plain(tag(item, "link")?);
            // открывать будем только обычные веб-адреса
            (!title.is_empty() && link.starts_with("https://"))
                .then(|| Card { source: "Новости игр".into(), title, body: "StopGame".into(), link, image: String::new() })
        })
        .take(20)
        .collect()
}

/// Уведомление Windows (XML «тоста»).
pub fn toast(app: &str, xml: &str) -> Option<Card> {
    let mut texts = xml.split("<text").skip(1).filter_map(|part| {
        let open = part.find('>')?;
        if part[..open].ends_with('/') || part[..open].contains("placement=\"attribution\"") {
            return None;
        }
        let end = part.find("</text>")?;
        let t = plain(&part[open + 1..end]);
        (!t.is_empty()).then_some(t)
    });
    let title = texts.next()?;
    let body = texts.collect::<Vec<_>>().join(" ");
    Some(Card { source: app_name(app), title, body, link: String::new(), image: String::new() })
}

/// Понятное имя программы из её идентификатора.
pub fn app_name(id: &str) -> String {
    let id = id.split('!').next().unwrap_or(id);
    let id = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let id = id.strip_suffix(".exe").unwrap_or(id);
    // «Microsoft.ScreenSketch_8wekyb3d8bbwe» — без хвоста издателя
    let id = id.split_once('_').map_or(id, |p| p.0);
    let last = id.rsplit('.').next().unwrap_or(id);
    if last.is_empty() { "Уведомление".into() } else { last.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_deals() {
        let json = r#"{"specials":{"items":[
            {"id":1,"name":"A","discount_percent":20,"original_price":1000,"final_price":800,"currency":"USD"},
            {"id":2,"name":"B","discount_percent":75,"original_price":4000,"final_price":999,"currency":"EUR"},
            {"id":2,"name":"B","discount_percent":75}]}}"#;
        let d = deals(json.as_bytes());
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].body, "−75%  ·  9.99 € вместо 40 €");
        assert_eq!(d[0].link, "https://store.steampowered.com/app/2/");
    }

    #[test]
    fn rss_and_toast() {
        let rss = "<rss><channel><title>x</title><item><title><![CDATA[Игра &amp; патч]]></title><link>https://stopgame.ru/1</link></item><item><title>bad</title><link>file:///c</link></item></channel></rss>";
        let n = news(rss);
        assert_eq!((n.len(), n[0].title.as_str()), (1, "Игра & патч"));
        let t = toast("com.squirrel.Discord.Discord", r#"<toast><visual><binding><text>Вася</text><text hint-maxLines="2">привет</text><text placement="attribution">x</text></binding></visual></toast>"#).unwrap();
        assert_eq!((t.source.as_str(), t.title.as_str(), t.body.as_str()), ("Discord", "Вася", "привет"));
        assert_eq!(app_name("Microsoft.ScreenSketch_8wekyb3d8bbwe!App"), "ScreenSketch");
    }
}
