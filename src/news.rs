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

/// ชื่อบริษัทภาษาอังกฤษของ ticker ต่างประเทศ/หุ้นแม่ DR ที่พบบ่อย (ใช้ทำ query ให้ตรงเรื่อง)
const US_NAMES: &[(&str, &str)] = &[
    ("NVDA", "Nvidia"),
    ("AMD", "AMD"),
    ("SONY", "Sony"),
    ("AAPL", "Apple"),
    ("MSFT", "Microsoft"),
    ("GOOGL", "Alphabet"),
    ("AMZN", "Amazon"),
    ("META", "Meta Platforms"),
    ("TSLA", "Tesla"),
    ("AVGO", "Broadcom"),
    ("TSM", "TSMC"),
    ("PLTR", "Palantir"),
    ("COIN", "Coinbase"),
    ("MSTR", "Strategy"),
    ("SNDK", "SanDisk"),
    ("RKLB", "Rocket Lab"),
    ("NTDOY", "Nintendo"),
    ("NFLX", "Netflix"),
    ("INTC", "Intel"),
    ("QCOM", "Qualcomm"),
    ("MU", "Micron"),
    ("ORCL", "Oracle"),
    ("CRM", "Salesforce"),
    ("UBER", "Uber"),
    ("BABA", "Alibaba"),
    ("JPM", "JPMorgan"),
    ("V", "Visa"),
    ("WMT", "Walmart"),
    ("LLY", "Eli Lilly"),
    ("UNH", "UnitedHealth"),
    ("XOM", "Exxon Mobil"),
    ("SPY", "S&P 500"),
    ("QQQ", "Nasdaq 100"),
    ("VOO", "S&P 500 ETF"),
    ("SCHD", "Schwab US Dividend"),
    ("SMCI", "Super Micro"),
    ("ARM", "Arm Holdings"),
    ("MRVL", "Marvell"),
    ("SNOW", "Snowflake"),
    ("SHOP", "Shopify"),
    ("DIS", "Disney"),
    ("KO", "Coca-Cola"),
    ("PEP", "PepsiCo"),
    ("NKE", "Nike"),
];

fn strip_mkt_suffix(sym: &str) -> String {
    let s = sym.trim().to_uppercase();
    s.trim_end_matches(".BK")
        .trim_end_matches(".US")
        .trim_end_matches(".JK")
        .trim_end_matches(".HK")
        .trim_end_matches(".SS")
        .to_string()
}

/// ตรวจว่าเป็น DR ไทย (ticker ลงท้าย 80/19 ฯลฯ หรือชื่อขึ้นต้น DR / มี #KTB) → คืน (ticker แม่, คำค้น)
fn dr_query(symbol: &str, name: &str) -> Option<(String, String)> {
    let s = strip_mkt_suffix(symbol);
    let digits = s.chars().rev().take_while(|c| c.is_ascii_digit()).count();
    let base = if digits >= 2 { &s[..s.len() - digits] } else { "" };
    let nm = name.trim();
    let nm_up = nm.to_uppercase();
    let looks_dr = symbol.to_uppercase().ends_with(".BK")
        && digits >= 2
        && base.len() >= 2
        && base.chars().all(|c| c.is_ascii_alphabetic())
        || nm_up.starts_with("DR ")
        || nm_up.starts_with("DR.")
        || nm_up.contains('#');
    if !looks_dr {
        return None;
    }
    let core = if digits >= 2 && base.len() >= 2 && base.chars().all(|c| c.is_ascii_alphabetic()) {
        base.to_string()
    } else {
        // ชื่อแบบ "DR SNDK#KTB" → SNDK
        let t = nm_up
            .trim_start_matches("DR ")
            .trim_start_matches("DR.")
            .trim()
            .to_string();
        let t = t.split('#').next().unwrap_or("").split_whitespace().next().unwrap_or("").to_string();
        if t.is_empty() { return None; }
        t
    };
    let known = US_NAMES
        .iter()
        .find(|(k, _)| *k == core)
        .map(|(_, v)| v.to_string());
    let term = known.unwrap_or_else(|| core.clone());
    Some((core, term))
}

/// อายุข่าวสูงสุดที่ยอมรับ (วัน) — ทอง 3 วัน, อื่น ๆ 7 วัน
pub fn news_max_age_days(market: &str) -> i64 {
    if market.trim().eq_ignore_ascii_case("GOLD") { 3 } else { 7 }
}

/// ดึง Google News RSS — เติม when:Nd + แปลง DR ไทยเป็นหุ้นแม่ภาษาอังกฤษ + ใส่บริบทการเงิน
pub async fn build_params(symbol: &str, market: &str, name: &str) -> (String, String, String, String) {
    let m = market.trim().to_uppercase();
    let sym = symbol.trim().to_uppercase();
    let nm = name.trim();
    let mut use_th_locale = m == "TH";
    let q: String;
    if m == "GOLD" {
        q = "gold price XAU when:3d".into();
    } else if m == "CRYPTO" {
        let base = crypto_base(&sym);
        let kws = relevance_keywords(&sym, &m, nm);
        let main = kws
            .iter()
            .find(|k| k.chars().count() >= 4)
            .cloned()
            .or_else(|| kws.first().cloned())
            .unwrap_or_else(|| base.to_lowercase());
        q = format!("\"{}\" when:7d", main);
    } else if m == "TH" {
        if let Some((core, term)) = dr_query(&sym, nm) {
            // DR ไทย → ค้นหุ้นแม่ภาษาอังกฤษในหมวดหุ้นต่างประเทศ
            use_th_locale = false;
            let tail = if term != core { format!("\"{}\" OR \"{}\"", term, core) } else { format!("\"{}\"", core) };
            q = format!("{} (stock OR earnings OR price) when:7d", tail);
        } else {
            let label = if nm.is_empty() { sym.clone() } else { nm.to_string() };
            q = format!("\"{}\" หุ้น when:7d", label);
        }
    } else {
        let core = strip_mkt_suffix(&sym);
        let name_term = if !nm.is_empty() && nm.to_uppercase() != sym {
            nm.to_string()
        } else {
            US_NAMES
                .iter()
                .find(|(k, _)| *k == core)
                .map(|(_, v)| v.to_string())
                .unwrap_or_else(|| core.clone())
        };
        let tail = if name_term != core { format!("\"{}\" OR \"{}\"", name_term, core) } else { format!("\"{}\"", core) };
        q = format!("{} (stock OR earnings OR price) when:7d", tail);
    }
    let (hl, gl, ceid) = if use_th_locale { ("th", "TH", "TH:th") } else { ("en-US", "US", "US:en") };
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

const MAJOR_SOURCES: &[&str] = &[
    "reuters", "bloomberg", "cnbc", "financial times", "ft.com", "wall street journal", "wsj",
    "barron", "marketwatch", "investing.com", "the economist", "nikkei", "yahoo finance",
    "coindesk", "cointelegraph", "the block", "decrypt", "benzinga", "seeking alpha",
    "motley fool", "business insider", "fortune", "forbes", "axios", "the verge", "techcrunch",
    "thansettakij", "kaohoon", "prachachat", "efinancethai", "hoonmail", "bangkok post",
    "the nation", "thairath", "money and banking", "การเงินธนาคาร", "ประชาชาติ", "ทันหุ้น",
    "กรุงเทพธุรกิจ", "ผู้จัดการ", "มติชน", "ฐานเศรษฐกิจ",
];

const IMPORTANT_WORDS: &[&str] = &[
    "earnings", "results", "revenue", "profit", "guidance", "dividend", "buyback", "acquisition",
    "acquire", "merger", "deal", "partnership", "lawsuit", "investigation", "fine", "ceo", "cfo",
    "resign", "layoff", "strike", "recall", "approval", "fda", "launch", "price target", "upgrade",
    "downgrade", "analyst", "cuts", "hike", "etf", "hack", "exploit", "bankrupt", "halving",
    "งบ", "กำไร", "ขาดทุน", "ปันผล", "ควบรวม", "เข้าซื้อ", "ลงทุน", "ราคาเป้าหมาย", "ฟ้อง", "ปรับเพิ่ม",
    "ปรับลด", "หุ้น", "ตลาด", "รายได้", "คำสั่งซื้อ", "نتاج", "ผลประกอบการ", "ประชุม", "นักวิเคราะห์",
];

/// ให้คะแนนความสำคัญข่าวแบบ heuristic ก่อนส่ง AI
fn news_score(title: &str, source: &str, ts: i64, now: i64, sym_hint: &str, name_hint: &str) -> f64 {
    let lower = title.to_lowercase();
    let src = source.to_lowercase();
    let mut score = 0.0f64;
    if ts > 0 {
        let age_h = ((now - ts).max(0) as f64) / 3600.0;
        if age_h <= 24.0 { score += 3.0; }
        else if age_h <= 72.0 { score += 1.5; }
        else if age_h <= 168.0 { score += 0.5; }
    }
    let sym = sym_hint.trim().to_lowercase();
    if !sym.is_empty() {
        let base = strip_mkt_suffix(&sym).to_lowercase();
        for t in [sym.as_str(), base.as_str()] {
            if t.len() >= 2 && kw_hit(&lower, t) {
                score += 2.0;
                if lower.starts_with(t) { score += 0.5; }
                break;
            }
        }
    }
    let mut nm_added = false;
    for w in name_hint.trim().to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()) {
        if w.len() >= 4 && kw_hit(&lower, w) {
            score += 1.5;
            nm_added = true;
            break;
        }
    }
    let _ = nm_added;
    if MAJOR_SOURCES.iter().any(|m| src.contains(m)) { score += 2.0; }
    if IMPORTANT_WORDS.iter().any(|w| lower.contains(w)) { score += 1.0; }
    score
}

pub fn parse_rss(
    xml: &str,
    query: &str,
    limit: usize,
    keywords: &[String],
    max_age_days: i64,
    symbol: &str,
    name: &str,
) -> Value {
    let mut reader = Reader::from_str(xml);
    reader.trim_text(false);
    let mut cands: Vec<(f64, Value)> = Vec::new();
    let mut seen_titles: Vec<Vec<String>> = Vec::new();
    let mut cur: Option<Value> = None;
    let mut in_item = false;
    let mut buf = Vec::new();
    let mut cur_field = String::new();
    let now = chrono::Utc::now().timestamp();
    let cutoff = if max_age_days > 0 { now - max_age_days * 86400 } else { 0 };
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name_ev = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name_ev == "item" {
                    in_item = true;
                    cur = Some(json!({}));
                } else if in_item {
                    cur_field = name_ev;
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
                let name_ev = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name_ev == "item" {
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
                            // กรองอายุข่าว (กันข่าวเก่าหลายเดือนหลุดเข้ามาเป็นข่าววันนี้)
                            let too_old = ts > 0 && cutoff > 0 && ts < cutoff;
                            if !junk && !too_old && !is_dup_title(&title, &seen_titles) {
                                seen_titles.push(title_tokens(&lower));
                                let sc = news_score(&title, &src, ts, now, symbol, name);
                                let item = json!({
                                    "title": title,
                                    "link": xml_default(&obj, "link"),
                                    "source": src,
                                    "published": xml_default(&obj, "published"),
                                    "ts": ts,
                                    "snippet": desc.chars().take(400).collect::<String>(),
                                    "_score": sc,
                                });
                                cands.push((sc, item));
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
    }
    // เรียงตามคะแนนความสำคัญ (สดใหม่ + ตรงตัวสินทรัพย์ + สำนักข่าวหลัก + คำสำคัญ), เสมอด้วยเวลาใหม่สุด
    cands.sort_by(|a, b| {
        b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| {
            let ta = a.1.get("ts").and_then(|x| x.as_i64()).unwrap_or(0);
            let tb = b.1.get("ts").and_then(|x| x.as_i64()).unwrap_or(0);
            tb.cmp(&ta)
        })
    });
    let mut items: Vec<Value> = Vec::new();
    let mut fallback: Vec<Value> = Vec::new();
    for (_, item) in cands {
        let title = item.get("title").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
        let hit = keywords.is_empty() || keywords.iter().any(|k| kw_hit(&title, k));
        if hit {
            if items.len() < limit { items.push(item); }
        } else if fallback.len() < limit {
            fallback.push(item);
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
    for it in items.iter_mut() {
        if let Some(o) = it.as_object_mut() { o.remove("_score"); }
    }
    json!({ "items": items, "query": query, "ts": now })
}

fn xml_default(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// Google ใส่ source ไว้ใน <source url="...">SITE</source>
fn extract_source(desc: &str) -> String {
    let _ = desc;
    String::new()
}
