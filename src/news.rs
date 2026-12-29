use quick_xml::events::Event;
use quick_xml::Reader;
use serde_json::{json, Value};

pub fn strip_html(s: &str) -> String {
    // ลบแท็กแบบง่าย ๆ + แปลง entity ที่พบบ่อย (Google RSS ส่ง &nbsp; มาด้วย)
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let t = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace('\u{00a0}', " ");
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn cleanup_title(title: &str, src: &str) -> String {
    let mut t = title.trim().to_string();
    if !src.is_empty() {
        let suf = format!(" - {}", src);
        if t.ends_with(&suf) {
            t = t[..t.len() - suf.len()].trim().to_string();
        }
    }
    t
}

/// แยก pubDate RFC822 → unix ts
pub fn parse_rfc822(s: &str) -> i64 {
    mailparse::dateparse(s).map(|d| d).unwrap_or(0)
}

const CRYPTO_NAMES: &[(&str, &str)] = &[
    ("BTC", "Bitcoin"),
    ("ETH", "Ethereum"),
    ("SOL", "Solana"),
    ("XRP", "XRP"),
    ("DOGE", "Dogecoin"),
    ("ADA", "Cardano"),
    ("BNB", "BNB"),
    ("LTC", "Litecoin"),
    ("DOT", "Polkadot"),
    ("AVAX", "Avalanche"),
    ("LINK", "Chainlink"),
    ("XLM", "Stellar"),
    ("TRX", "Tron"),
    ("SHIB", "Shiba Inu"),
];

fn crypto_base(sym: &str) -> String {
    sym.trim()
        .trim_end_matches("USDT")
        .trim_end_matches("USDC")
        .trim_end_matches("USD")
        .trim_end_matches("BUSD")
        .trim_end_matches("FDUSD")
        .to_string()
}

/// คำหลักที่ข่าวต้องพูดถึง (ใช้กรองข่าวคริปโตที่ไม่เกี่ยวกับเหรียญนั้น)
pub fn relevance_keywords(symbol: &str, market: &str, name: &str) -> Vec<String> {
    if !market.trim().eq_ignore_ascii_case("CRYPTO") {
        return Vec::new();
    }
    let base = crypto_base(&symbol.trim().to_uppercase());
    let mut out: Vec<String> = Vec::new();
    let nm = name.trim().to_lowercase();
    if !nm.is_empty() && nm.len() <= 24 && nm != base.to_lowercase() {
        out.push(nm);
        // ชื่อไทย/ชื่อมีคำอื่นปน เช่น "Bitcoin (BTC)" → เก็บคำแรกด้วย
        if let Some(first) = out[0].split(|c: char| c.is_whitespace() || c == '(').next() {
            let f = first.trim().to_string();
            if f.len() >= 3 && !out.contains(&f) {
                out.push(f);
            }
        }
    }
    for (k, v) in CRYPTO_NAMES {
        if *k == base {
            let vv = v.to_lowercase();
            if !out.contains(&vv) {
                out.push(vv);
            }
        }
    }
    let b = base.to_lowercase();
    if b.len() >= 2 && !out.contains(&b) {
        out.push(b);
    }
    out
}

fn kw_hit(lower: &str, kw: &str) -> bool {
    if kw.len() >= 5 {
        return lower.contains(kw);
    }
    // คำสั้น (เช่น btc, sol) ต้องตรงเป็นคำเต็ม
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| w == kw)
}

/// ดึง Google News RSS
pub async fn build_params(symbol: &str, market: &str, name: &str) -> (String, String, String, String) {
    let m = market.trim().to_uppercase();
    let sym = symbol.trim().to_uppercase();
    let nm = name.trim();
    let q: String;
    if m == "GOLD" {
        q = "gold price XAU".into();
    } else if m == "CRYPTO" {
        let base = crypto_base(&sym);
        let kws = relevance_keywords(&sym, &m, nm);
        let main = kws
            .iter()
            .find(|k| k.chars().count() >= 4)
            .cloned()
            .or_else(|| kws.first().cloned())
            .unwrap_or_else(|| base.to_lowercase());
        q = format!("\"{}\"", main);
    } else if m == "TH" {
        q = format!("{} หุ้น", if nm.is_empty() { sym.as_str() } else { nm });
    } else {
        q = format!("{} stock", if nm.is_empty() { sym.as_str() } else { nm });
    }
    let (hl, gl, ceid) = if m == "TH" { ("th", "TH", "TH:th") } else { ("en-US", "US", "US:en") };
    (
        format!(
            "https://news.google.com/rss/search?q={}&hl={}&gl={}&ceid={}",
            urlencode(&q), hl, gl, ceid
        ),
        q,
        m.to_string(),
        format!("{}|{}|{}", m, sym, nm),
    )
}

pub fn urlencode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn title_tokens(lower: &str) -> Vec<String> {
    const STOP: &[&str] = &["the", "and", "for", "with", "after", "from", "that", "this", "will", "its", "are", "was", "has", "have", "into", "over", "than", "but", "not", "you", "your", "what", "how", "why", "could", "would", "should", "about", "amid", "says", "say", "more", "new", "now", "out", "off", "its", "as", "at", "on", "in", "of", "to", "by"];
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 3 && !STOP.contains(w))
        .map(|w| w.to_string())
        .collect()
}

fn is_dup_title(t: &str, seen: &[Vec<String>]) -> bool {
    let cur = title_tokens(&t.to_lowercase());
    if cur.len() < 3 {
        return false;
    }
    for prev in seen {
        if prev.len() < 3 {
            continue;
        }
        let mut inter = 0usize;
        for w in &cur {
            if prev.contains(w) {
                inter += 1;
            }
        }
        let union = cur.len() + prev.len() - inter;
        let jac = inter as f64 / union.max(1) as f64;
        if jac >= 0.55 {
            return true;
        }
    }
    false
}

fn is_junk_title(lower: &str) -> bool {
    lower.contains("prediction market")
        || lower.contains("price range on ")
        || (lower.contains("price at ") && lower.contains(" est"))
        || lower.contains("crypto prediction")
}

pub fn parse_rss(xml: &str, query: &str, limit: usize, keywords: &[String]) -> Value {
    let mut reader = Reader::from_str(xml);
    reader.trim_text(false);
    let mut items: Vec<Value> = Vec::new();
    let mut fallback: Vec<Value> = Vec::new();
    let mut seen_titles: Vec<Vec<String>> = Vec::new();
    let mut cur: Option<Value> = None;
    let mut in_item = false;
    let mut buf = Vec::new();
    let mut cur_field = String::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name == "item" {
                    in_item = true;
                    cur = Some(json!({}));
                } else if in_item {
                    cur_field = name;
                }
            }
            Ok(Event::Text(t)) => {
                if in_item {
                    let txt = t.unescape().unwrap_or_default().to_string();
                    if !txt.trim().is_empty() {
                        if let Some(obj) = cur.as_mut() {
                            let field = match cur_field.as_str() {
                                "title" => Some("title"),
                                "link" => Some("link"),
                                "pubDate" => Some("published"),
                                "description" => Some("desc_raw"),
                                "source" => Some("source_raw"),
                                _ => None,
                            };
                            if let Some(f) = field {
                                obj[f] = json!(txt.trim());
                            }
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name == "item" {
                    if let Some(obj) = cur.take() {
                        let src0 = strip_html(&xml_default(&obj, "source_raw"));
                        let src = if !src0.is_empty() { src0 } else { extract_source(&xml_default(&obj, "desc_raw")) };
                        let title = cleanup_title(&xml_default(&obj, "title"), &src);
                        let desc = strip_html(&xml_default(&obj, "desc_raw"));
                        let mut desc = if desc.starts_with(&title) {
                            desc[title.len()..].trim().trim_start_matches(' ').trim_start_matches('-').trim_start_matches('·').trim_start_matches('|').trim().to_string()
                        } else { desc };
                        if !src.is_empty() && desc.starts_with(&src) {
                            desc = desc[src.len()..].trim().trim_start_matches(' ').trim_start_matches('-').trim().trim_start_matches('·').trim().trim_start_matches('|').trim().to_string();
                        }
                        if desc == src || desc == title || desc.len() < 4 {
                            desc.clear();
                        }
                        let ts = parse_rfc822(&xml_default(&obj, "published"));
                        if !title.is_empty() {
                            let lower = title.to_lowercase();
                            let junk = is_junk_title(&lower);
                            let item = json!({
                                "title": title,
                                "link": xml_default(&obj, "link"),
                                "source": src,
                                "published": xml_default(&obj, "published"),
                                "ts": ts,
                                "snippet": desc.chars().take(400).collect::<String>(),
                            });
                            if !junk && !is_dup_title(&title, &seen_titles) {
                                let hit = keywords.is_empty() || keywords.iter().any(|k| kw_hit(&lower, k));
                                seen_titles.push(title_tokens(&lower));
                                if hit {
                                    items.push(item);
                                } else if fallback.len() < limit && keywords.is_empty() == false {
                                    fallback.push(item);
                                }
                            }
                        }
                    }
                    in_item = false;
                    cur_field.clear();
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
        if items.len() >= limit {
            break;
        }
    }
    // ถ้ากรองคำหลักแล้วเหลือน้อยเกินไป (ไม่ถึง 4) → เติมข่าวที่ถูกคัดออกมาแทน
    if items.len() < 4 && !fallback.is_empty() {
        for it in fallback {
            if items.len() >= limit {
                break;
            }
            items.push(it);
        }
    }
    json!({ "items": items, "query": query, "ts": chrono::Utc::now().timestamp() })
}

fn xml_default(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// Google ใส่ source ไว้ใน <source url="...">SITE</source>
fn extract_source(desc: &str) -> String {
    let _ = desc;
    String::new()
}
