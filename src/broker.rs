use serde_json::{json, Value};
use std::collections::HashMap;

use crate::api::guess_market;
use crate::cache::Store;
use crate::server::AppState;

const BN_HOSTS: &[&str] = &["api.binance.com", "data-api.binance.vision", "api1.binance.com"];

/// Binance คืนตัวเลขเป็น string — parse ได้ทั้ง number/string
fn f64_of(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
}

pub fn normalize_symbol(market: &str, symbol: &str) -> (String, String) {
    let s = symbol.trim().to_uppercase().replace(' ', "");
    let m = market.trim().to_uppercase();
    if m == "GOLD" { return ("XAU".into(), "GOLD".into()); }
    if m == "CRYPTO" {
        for suf in ["USDT", "USDC", "BUSD", "FDUSD", "TUSD", "BTC", "ETH", "BNB", "TRY", "EUR"] {
            if s.ends_with(suf) && s.len() > suf.len() {
                return (s.clone(), m);
            }
        }
        return (format!("{}USDT", s), m);
    }
    if m == "TH" { return (if s.ends_with(".BK") { s } else { format!("{}.BK", s) }, m); }
    if m == "JP" { return (if s.ends_with(".T") { s } else { format!("{}.T", s) }, m); }
    if m == "CN" {
        if s.ends_with(".SS") || s.ends_with(".SZ") || s.ends_with(".HK") { return (s, m); }
        if s.len() == 6 && s.chars().all(|c| c.is_ascii_digit()) {
            let suf = if s.starts_with("60") || s.starts_with("68") || s.starts_with("90") { ".SS" } else { ".SZ" };
            return (format!("{}{}", s, suf), m);
        }
        return (s, m);
    }
    (s, m)
}

/// ดึง Yahoo chart + ตั้งแคชชื่อ asset ด้วย (ชื่อไทยจาก disp map + ชื่ออังกฤษจาก shortName)
pub async fn yahoo_chart(st: &AppState, symbol: &str, range: &str, interval: &str, mode: &str, exchange_hint: Option<usize>) -> Option<Value> {
    let url = format!(
        "https://query1.finance.yahoo.com/v8/finance/chart/{}?range={}&interval={}&includePrePost=false&events=div%2Csplit",
        url_encode(symbol), range, interval
    );
    let r = st.http.get(&url).send().await.ok()?;
    if !r.status().is_success() { return None; }
    let j: Value = r.json().await.ok()?;
    let chart = j.get("chart")?;
    if let Some(e) = chart.get("error").and_then(|x| x.as_str()) {
        if !e.is_empty() { return None; }
    }
    let res = chart.get("result")?.as_array()?;
    let r0 = exchange_hint.and_then(|h| res.get(h)).or_else(|| res.first())?;
    let meta = r0.get("meta")?;
    let price = meta.get("regularMarketPrice")?.as_f64()?;
    let prev = meta.get("chartPreviousClose").and_then(|x| x.as_f64())
        .or_else(|| meta.get("previousClose").and_then(|x| x.as_f64()))
        .unwrap_or(price);
    let ts = r0.get("timestamp").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
    let quotes = r0.get("indicators").and_then(|x| x.get("quote")).and_then(|x| x.as_array())
        .and_then(|q| q.first()).cloned().unwrap_or(json!({}));
    let closes = quotes.get("close").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let stamps = r0.get("timestamp").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let mut points: Vec<Value> = Vec::new();
    for i in 0..stamps.len().min(closes.len()) {
        if let (Some(tsv), Some(cv)) = (stamps.get(i).and_then(|x| x.as_f64()), closes.get(i).and_then(|x| x.as_f64())) {
            points.push(json!([tsv as i64, cv]));
        }
    }
    let _ = ts;
    let name_en = meta.get("shortName").and_then(|x| x.as_str()).unwrap_or(symbol);
    let currency = meta.get("currency").and_then(|x| x.as_str()).unwrap_or("USD");
    let (name_th, _name_e2, _src) = resolve_thai_name(&st.store, "US", symbol, name_en);
    let out = json!({
        "symbol": symbol,
        "price": price,
        "currency": currency,
        "name": name_th,
        "nameEn": name_en,
        "change": (price - prev),
        "changePct": if prev != 0.0 { (price - prev) / prev * 100.0 } else { 0.0 },
        "prevClose": prev,
        "ts": chrono::Utc::now().timestamp(),
        "source": "yahoo",
    });
    let mut out = out;
    if mode != "quote" {
        out["points"] = json!(points);
    }
    Some(out)
}

/// Yahoo search → symbol/name (search ยังใช้ API เดิม)
pub async fn search(st: &AppState, q: &str) -> Value {
    let url = format!(
        "https://query2.finance.yahoo.com/v1/finance/search?q={}&quotesCount=8&newsCount=0",
        url_encode(q)
    );
    let r = match st.http.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => return json!([]),
    };
    let j: Value = match r.json().await { Ok(j) => j, Err(_) => return json!([]) };
    let mut out = Vec::new();
    if let Some(quotes) = j.get("quotes").and_then(|x| x.as_array()) {
        for it in quotes.iter().take(8) {
            let sym = it.get("symbol").and_then(|x| x.as_str()).unwrap_or("");
            if sym.is_empty() { continue; }
            let name_en = it.get("shortname").or(it.get("longname")).and_then(|x| x.as_str()).unwrap_or(sym);
            let ex = it.get("exchangeDisplay").or(it.get("exchDisp")).and_then(|x| x.as_str()).unwrap_or("");
            let qtype = it.get("quoteType").and_then(|x| x.as_str()).unwrap_or("EQUITY");
            let mut mkt = match ex {
                "HKG" | "SHH" | "SHZ" => "CN",
                "JPX" => "JP",
                "BKK" => "TH",
                "TOR" | "NMS" | "NYQ" | "PNK" | "ASE" | "GER" | "FRA" => "US",
                "CME" | "COMEX" => "GOLD",
                "CRY" => "CRYPTO",
                _ => if qtype == "CRYPTOCURRENCY" { "CRYPTO" } else { "" },
            };
            if mkt.is_empty() { mkt = guess_market(sym); }
            let (t_name, _e2, _src2) = resolve_thai_name(&st.store, mkt, sym, name_en);
            out.push(json!({
                "symbol": sym,
                "name": if t_name.is_empty() { name_en } else { t_name.as_str() },
                "nameEn": name_en,
                "exchange": ex,
                "market": mkt,
                "type": qtype.to_lowercase(),
                "currency": it.get("currency").and_then(|x| x.as_str()).unwrap_or(""),
            }));
        }
    }
    json!(out)
}

/// หลายแหล่ง + cache — รับ (ชื่อไทย, ชื่ออังกฤษ, src)
/// ชื่อไทยที่รู้จัก (SET ยอดนิยม) — ใช้แสดง displayName ในหน้าเพิ่มสินทรัพย์
const TH_NAMES: &[(&str, &str)] = &[
    ("PTT", "ปตท."), ("PTTEP", "ปตท. สำรวจและผลิตปิโตรเลียม"), ("PTTOR", "ปตท. น้ำมันและการค้าปลีก"),
    ("KBANK", "ธนาคารกสิกรไทย"), ("SCB", "ธนาคารไทยพาณิชย์"), ("BBL", "ธนาคารกรุงเทพ"),
    ("KTB", "ธนาคารกรุงไทย"), ("TTB", "ทหารไทยธนชาต"), ("BAY", "ธนาคารกรุงศรีอยุธยา"),
    ("CPALL", "ซีพี ออลล์"), ("CPN", "เซ็นทรัลพัฒนา"), ("CRC", "เซ็นทรัล รีเทล"),
    ("AOT", "ท่าอากาศยานไทย"), ("ADVANC", "แอดวานซ์ อินโฟร์ เซอร์วิส"), ("TRUE", "ทรู คอร์ปอเรชั่น"),
    ("DELTA", "เดลต้า อีเลคโทรนิคส์"), ("GULF", "กัลฟ์ เอ็นเนอร์จี ดีเวลลอปเมนท์"), ("BDMS", "กรุงเทพดุสิตเวชการ"),
    ("BH", "โรงพยาบาลบำรุงราษฎร์"), ("MINT", "ไมเนอร์ อินเตอร์เนชั่นแนล"), ("CENTEL", "เซ็นทรัลพลาซา"),
    ("GLOBAL", "สยามโกลบอลเฮ้าส์"), ("HMPRO", "โฮมโปร"), ("IVL", "อินโดรามา เวนเจอร์ส"),
    ("PTG", "พีทีจี เอ็นเนอร์ยี่"), ("TOP", "ไทยออยล์"), ("SPRC", "สตาร์ ปิโตรเลียม รีไฟน์นิ่ง"),
    ("IRPC", "ไออาร์พีซี"), ("BANPU", "บ้านปู"), ("SCGP", "เอสซีจี แพคเกจจิ้ง"),
    ("SCC", "ปูนซิเมนต์ไทย"), ("TCAP", "ธนาคารทิสโก้"), ("KTC", "บัตรกรุงไทย"),
    ("MTC", "เมืองไทย แคปปิตอล"), ("TIDLOR", "ทิสโก้ ไฟแนนซ์"), ("SAWAD", "ศรีสวัสดิ์"),
    ("JMT", "เจ เอ็ม ที เน็ทเวอร์ค"), ("COM7", "คอมเซเว่น"), ("BEAUTY", "บิวตี้ คอมมูนิตี้"),
    ("THCOM", "ไทยคม"), ("PRM", "พริมา มารีน"), ("BGRIM", "บี.กริม เพาเวอร์"),
    ("GPSC", "โกลบอล เพาเวอร์ ซินเนอร์ยี่"), ("EA", "พลังงานบริสุทธิ์"), ("RATCH", "ราช กรุ๊ป"),
    ("LH", "แลนด์ แอนด์ เฮ้าส์"), ("AP", "เอพี ไทยแลนด์"), ("PRUKSA", "พฤกษา โฮลดิ้ง"),
    ("NOBLE", "โนเบิล ดีเวลลอปเมนท์"), ("SIRI", "แสนสิริ"), ("QH", "ควอลิตี้เฮ้าส์"),
];

/// Yahoo คืน shortName แบบ "PTT_PTT" / "KBANK_KASIKORNBANK" — ตัด prefix ticker ออก
pub fn clean_yahoo_name(symbol: &str, raw: &str) -> String {
    let base = symbol.split('.').next().unwrap_or(symbol).to_uppercase();
    let mut s = raw.trim().to_string();
    let pref = format!("{}_", base);
    if s.to_uppercase().starts_with(&pref) {
        s = s[pref.len()..].to_string();
    }
    s = s.replace('_', " ");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() || s.eq_ignore_ascii_case(symbol) || s.eq_ignore_ascii_case(&base) {
        base
    } else {
        s
    }
}

pub fn thai_alias(mkt: &str, sym: &str) -> Option<&'static str> {
    if mkt != "TH" { return None; }
    let base = sym.split('.').next().unwrap_or(sym).to_uppercase();
    TH_NAMES.iter().find(|(t, _)| *t == base).map(|(_, n)| *n)
}

pub fn resolve_thai_name(st: &Store, mkt: &str, sym: &str, name_en: &str) -> (String, String, String) {
    let clean = clean_yahoo_name(sym, name_en);
    if let Some((_form, t, e, _ccy)) = st.get_name(mkt, sym, 60 * 60 * 24 * 30) {
        // cache อาจเป็นชื่อเก่าที่ยังไม่สะอาด — ถ้าไม่มีชื่อไทย alias ให้ใช้ชื่อที่ clean แล้ว
        let t2 = if t.is_empty() || t.contains('_') { thai_alias(mkt, sym).unwrap_or("").to_string() } else { t.clone() };
        let e2 = if e.contains('_') { clean.clone() } else { e.clone() };
        if t2 != t || e2 != e {
            st.set_name(mkt, sym, &t2, &e2, None, "clean");
        }
        return (t2, e2, "cache".into());
    }
    let th = thai_alias(mkt, sym).unwrap_or("").to_string();
    st.set_name(mkt, sym, &th, &clean, None, "yahoo");
    (th, clean, "yahoo".into())
}

/// quote binance → fallback coingecko
pub async fn crypto_quote(st: &AppState, symbol: &str, mode: &str) -> Option<Value> {
    let (b, _) = normalize_symbol("CRYPTO", symbol);
    for host in BN_HOSTS {
        let url = format!("https://{}/api/v3/ticker/24hr?symbol={}", host, b);
        match st.http.get(&url).send().await {
            Ok(r) if r.status().is_success() => {
                if let Ok(j) = r.json::<Value>().await {
                    let price = f64_of(&j.get("lastPrice").cloned().unwrap_or(json!(0)))?;
                    if price <= 0.0 { continue; }
                    let prev = j.get("prevClosePrice").and_then(|x| f64_of(x)).unwrap_or(price);
                    let change = j.get("priceChange").and_then(|x| f64_of(x)).unwrap_or(price - prev);
                    let pct = j.get("priceChangePercent").and_then(|x| f64_of(x)).unwrap_or(0.0);
                    let mut out = json!({
                        "symbol": b,
                        "price": price,
                        "currency": "USD",
                        "change": change,
                        "changePct": pct,
                        "ts": chrono::Utc::now().timestamp(),
                        "source": "binance",
                        "name": format!("{}/USDT", b.trim_end_matches("USDT")),
                    });
                    if mode != "quote" {
                        let kurl = format!("https://{}/api/v3/klines?symbol={}&interval=1d&limit={}", host, b, 90);
                        if let Ok(r2) = st.http.get(&kurl).send().await {
                            if let Ok(j2) = r2.json::<Value>().await {
                                if let Some(k) = j2.as_array() {
                                    let pts: Vec<Value> = k.iter().filter_map(|x| {
                                        let a = x.as_array()?;
                                        let t = a.get(0).and_then(|v| f64_of(v))? as i64 / 1000;
                                        let c = a.get(4).and_then(|v| f64_of(v))?;
                                        if c <= 0.0 { return None; }
                                        Some(json!([t, c]))
                                    }).collect();
                                    out["points"] = json!(pts);
                                }
                            }
                        }
                    }
                    return Some(out);
                }
            }
            Ok(_r) => {}
            Err(_e) => {}
        }
    }
    // coingecko fallback — base mapping
    let base = symbol.trim_end_matches("USDT").trim_end_matches("USDC").trim_end_matches("USD").to_uppercase();
    let cid = match base.as_str() {
        "BTC" => "bitcoin", "ETH" => "ethereum", "SOL" => "solana", "ADA" => "cardano", "XRP" => "ripple",
        "DOGE" => "dogecoin", "BNB" => "binancecoin", "LTC" => "litecoin", "DOT" => "polkadot",
        "AVAX" => "avalanche-2", "LINK" => "chainlink", "MATIC" => "matic-network", "POL" => "polygon-ecosystem-token",
        "ATOM" => "cosmos", "NEAR" => "near", "APT" => "aptos", "ARB" => "arbitrum", "OP" => "optimism",
        "PEPE" => "pepe", "SHIB" => "shiba-inu", "UNI" => "uniswap", "AAVE" => "aave", "TON" => "the-open-network",
        _ => return None,
    };
    let url = format!("https://api.coingecko.com/api/v3/simple/price?ids={}&vs_currencies=usd&include_24hr_change=true", cid);
    let r = st.http.get(&url).send().await.ok()?;
    if !r.status().is_success() { return None; }
    let j: Value = r.json().await.ok()?;
    let d = j.get(cid)?;
    let price = f64_of(&d.get("usd").cloned().unwrap_or(json!(0)))?;
    let pct = d.get("usd_24h_change").and_then(|x| f64_of(x)).unwrap_or(0.0);
    Some(json!({
        "symbol": base,
        "price": price,
        "currency": "USD",
        "change": pct,
        "changePct": pct,
        "ts": chrono::Utc::now().timestamp(),
        "source": "coingecko",
        "name": base,
    }))
}

pub async fn lookup(st: &AppState, symbol: &str, market: &str, mode: &str) -> Option<Value> {
    let m = market.trim().to_uppercase();
    match m.as_str() {
        "GOLD" => lookup_gold(st, mode).await,
        "CRYPTO" => crypto_quote(st, symbol, mode).await,
        "FUND" => crate::funds::fund_probe(st, symbol).await,
        _ => lookup_stock(st, symbol, &m, mode).await,
    }
}

pub fn tf_params(tf: &str) -> (&'static str, &'static str) {
    match tf {
        "1h" => ("5d", "60m"),
        "4h" => ("1mo", "60m"),
        "1d" => ("6mo", "1d"),
        "1w" => ("5y", "1wk"),
        "1m" => ("5y", "1mo"),
        "15d" => ("1mo", "1d"),
        _ => ("1mo", "1d"),
    }
}

pub async fn lookup_tf(st: &AppState, symbol: &str, market: &str, tf: &str) -> Option<Value> {
    let m = market.trim().to_uppercase();
    if m == "GOLD" {
        let rng = if tf == "15d" || tf == "1h" || tf == "4h" { "1mo" } else { "5y" };
        let step = match tf { "1h" | "4h" => "60m", "1d" => "1d", "1w" => "1wk", _ => "1mo" };
        let mut out = yahoo_json(st, "GC=F", rng, step).await?;
        out = attach_name(st, "GOLD", "GC=F", out)?;
        out["symbol"] = json!("XAU");
        out["name"] = json!("ทองคำ (XAU/USD)");
        out["nameEn"] = json!("Gold (XAU/USD)");
        return Some(out);
    }
    if m == "CRYPTO" {
        let (range, step) = tf_params(tf);
        let _ = range;
        let _ = step;
        return crypto_tf(st, symbol, tf).await;
    }
    if m == "FUND" {
        let range = match tf {
            "f1m" | "1m" => "1m",
            "f3m" | "3m" | "1d" | "15d" | "1h" | "4h" => "3m",
            "f6m" | "6m" | "1w" => "6m",
            "f1y" | "1y" => "1y",
            "fall" | "all" => "5y",
            _ => "3m",
        };
        let pts = crate::funds::fund_points(st, symbol, range).await;
        if pts.is_empty() { return None; }
        let price = pts.last().and_then(|p| p.get(1)).and_then(|x| x.as_f64()).unwrap_or(0.0);
        let name = crate::funds::fund_name_pub(st, symbol).await.unwrap_or_else(|| symbol.to_string());
        return Some(json!({
            "symbol": symbol, "name": name, "price": price, "currency": "THB",
            "change": 0.0, "changePct": 0.0, "ts": chrono::Utc::now().timestamp(),
            "source": "aslan", "points": pts,
        }));
    }
    let (sym, _) = normalize_symbol(&m, symbol);
    let (range, step) = tf_params(tf);
    let out = yahoo_json(st, &sym, range, step).await?;
    attach_name(st, &m, &sym, out)
}

async fn lookup_stock(st: &AppState, symbol: &str, market: &str, mode: &str) -> Option<Value> {
    let (sym, _) = normalize_symbol(market, symbol);
    let (range, step) = match mode {
        "quote" => ("1d", "5m"),
        "hist1" => ("1mo", "1d"),
        "hist3" => ("3mo", "1d"),
        "hist12" => ("1y", "1d"),
        _ => ("1mo", "1d"),
    };
    let out = yahoo_json(st, &sym, range, step).await?;
    attach_name(st, market, &sym, out)
}

/// ต่อชื่อไทย/อังกฤษ + แคชชื่อลง sqlite
fn attach_name(st: &AppState, market: &str, sym: &str, mut out: Value) -> Option<Value> {
    let name_en = out.get("nameEn").and_then(|x| x.as_str()).unwrap_or(sym).to_string();
    let (t_th, t_en, _src) = resolve_thai_name(&st.store, market, sym, &name_en);
    out["name"] = json!(if t_th.is_empty() { t_en.clone() } else { t_th });
    out["nameEn"] = json!(t_en);
    Some(out)
}

async fn lookup_gold(st: &AppState, mode: &str) -> Option<Value> {
    let (range, step) = match mode {
        "quote" => ("1d", "5m"),
        "hist1" => ("30d", "1d"),
        "hist3" => ("3mo", "1d"),
        "hist12" => ("1y", "1d"),
        _ => ("1d", "5m"),
    };
    let out = yahoo_json(st, "GC=F", range, step).await?;
    let mut out = attach_name(st, "GOLD", "GC=F", out)?;
    out["symbol"] = json!("XAU");
    out["name"] = json!("ทองคำ (XAU/USD)");
    out["nameEn"] = json!("Gold (XAU/USD)");
    if mode != "quote" {
        let fx_usd = crate::fx::resolve_ccy("USD").0;
        if let Some(p) = out["price"].as_f64() {
            out["usdTHB"] = json!((fx_usd * 1000.0).round() / 1000.0);
            out["thbBaht"] = json!(((p * fx_usd * 0.965) / (31.1034768 / 15.244) * 100.0).round() / 100.0);
        }
    }
    Some(out)
}

async fn market_fill_thb(st: &AppState, _force: bool) -> Option<()> {
    let _ = &st;
    None
}

async fn crypto_tf(st: &AppState, symbol: &str, tf: &str) -> Option<Value> {
    let (b, _) = normalize_symbol("CRYPTO", symbol);
    let (interval, limit) = match tf {
        "1h" => ("1h", 120),
        "4h" => ("4h", 180),
        "1d" => ("1d", 120),
        "1w" => ("1w", 104),
        "1m" => ("1M", 60),
        "15d" => ("1d", 15),
        _ => ("1d", 120),
    };
    for host in BN_HOSTS {
        let url = format!("https://{}/api/v3/klines?symbol={}&interval={}&limit={}", host, b, interval, limit);
        if let Ok(r) = st.http.get(&url).send().await {
            if let Ok(j) = r.json::<Value>().await {
                if let Some(k) = j.as_array() {
                    let pts: Vec<Value> = k.iter().filter_map(|x| {
                        let a = x.as_array()?;
                        let t = a.get(0).and_then(|v| f64_of(v))? as i64 / 1000;
                        let c = a.get(4).and_then(|v| f64_of(v))?;
                        if c <= 0.0 { return None; }
                        Some(json!([t, c]))
                    }).collect();
                    let price = pts.last().and_then(|p| p.get(1)).and_then(|x| x.as_f64()).unwrap_or(0.0);
                    if price <= 0.0 { continue; }
                    return Some(json!({
                        "symbol": b,
                        "price": price,
                        "currency": "USD",
                        "change": 0.0,
                        "changePct": 0.0,
                        "ts": chrono::Utc::now().timestamp(),
                        "source": "binance",
                        "name": format!("{}/USDT", b.trim_end_matches("USDT")),
                        "points": pts,
                    }));
                }
            }
        }
    }
    None
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'=' | b'^' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/* ================= AI server-side (provider → broker) ================= */
pub async fn ai_reason(st: &AppState, provider: &str, form: &str, body: &Value) -> Value {
    let (base, key, model) = match ai_creds(st, provider, body) {
        Some(x) => x,
        None => return json!({ "error": "ยังไม่ได้ตั้งค่า AI provider" }),
    };
    let _ = form;
    let messages: Value = if let Some(m) = body.get("messages").and_then(|x| x.as_array()) {
        Value::Array(m.clone())
    } else {
        let prompt = body.get("prompt").and_then(|x| x.as_str()).unwrap_or("");
        if prompt.is_empty() { return json!({ "error": "prompt required" }); }
        json!([{ "role": "user", "content": prompt }])
    };
    let temperature = body.get("temperature").and_then(|x| x.as_f64()).unwrap_or(0.35);
    let max_tokens = body.get("max_tokens").and_then(|x| x.as_u64()).unwrap_or(2000);
    call_chat_messages(st, &base, &key, &model, messages, temperature, max_tokens).await
}

pub async fn ai_test(st: &AppState, provider: &str, body: &Value) -> Value {
    let (base, key, model) = match ai_creds(st, provider, body) {
        Some(x) => x,
        None => return json!({ "ok": false, "error": "no credentials — ใส่ Base URL + API Key" }),
    };
    let v = call_chat_messages(st, &base, &key, &model, json!([{ "role": "user", "content": "ตอบคำเดียว: OK" }]), 0.0, 16).await;
    if v.get("error").is_some() { return v; }
    json!({ "ok": true, "model": model, "text": v.get("text").cloned().unwrap_or(json!("")) })
}

/// เรียก {base}/chat/completions แบบ OpenAI-compatible (server-side → ไม่ติด CORS)
pub async fn call_chat_messages(st: &AppState, base: &str, key: &str, model: &str, messages: Value, temperature: f64, max_tokens: u64) -> Value {
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let body = json!({
        "model": model,
        "messages": messages,
        "temperature": temperature,
        "max_tokens": max_tokens,
    });
    let payload = body.to_string();
    // ยิงซ้ำ 1 ครั้งเมื่อโดน 429/5xx หรือ network error (พร้อมรอแบบ backoff)
    let mut last: Option<reqwest::Response> = None;
    let mut last_err: Option<reqwest::Error> = None;
    for attempt in 0..3u8 {
        let mut req = st.http.post(&url).header("Content-Type", "application/json");
        if !key.is_empty() { req = req.header("Authorization", format!("Bearer {}", key)); }
        match req.body(payload.clone()).send().await {
            Ok(r) => {
                let sc = r.status().as_u16();
                if (sc == 429 || sc >= 500) && attempt < 2 {
                    last = Some(r);
                    tokio::time::sleep(std::time::Duration::from_millis(if attempt == 0 { 900 } else { 2000 })).await;
                    continue;
                }
                last = Some(r);
                break;
            }
            Err(e) => {
                last_err = Some(e);
                if attempt < 2 {
                    tokio::time::sleep(std::time::Duration::from_millis(if attempt == 0 { 700 } else { 1600 })).await;
                    continue;
                }
                break;
            }
        }
    }
    match last {
        Some(r) if r.status().is_success() => {
            match r.json::<Value>().await {
                Ok(j) => {
                    let msg = j.get("choices").and_then(|c| c.get(0)).and_then(|c| c.get("message"));
                    let mut text = String::new();
                    if let Some(m) = msg {
                        match m.get("content") {
                            Some(Value::String(s)) => text = s.clone(),
                            Some(Value::Array(parts)) => {
                                // OpenRouter/Anthropic-style: content เป็น array ของ {type:"text", text:"..."}
                                for p in parts {
                                    if let Some(t) = p.get("text").and_then(|x| x.as_str()) {
                                        text.push_str(t);
                                    }
                                }
                            }
                            _ => {}
                        }
                        // โมเดล reasoning (deepseek-r1 / -reasoning): content อาจว่างแล้วไปอยู่ใน reasoning_content
                        if text.trim().is_empty() {
                            if let Some(rc) = m.get("reasoning_content").and_then(|x| x.as_str()) {
                                text = rc.to_string();
                            } else if let Some(rc) = m.get("reasoning").and_then(|x| x.as_str()) {
                                text = rc.to_string();
                            }
                        }
                    }
                    if text.trim().is_empty() {
                        return json!({ "error": "AI ตอบกลับว่าง (content ว่าง) — โมเดลอาจใช้ token หมดไปกับ reasoning; ลองเปลี่ยนโมเดลหรือเพิ่ม max_tokens" });
                    }
                    json!({ "ok": true, "text": text })
                }
                Err(e) => json!({ "error": format!("bad ai response: {}", e) }),
            }
        }
        Some(r) => {
            let status = r.status().as_u16();
            let txt = r.text().await.unwrap_or_default();
            json!({ "error": format!("AI HTTP {} {}", status, txt.chars().take(160).collect::<String>()) })
        }
        None => json!({ "error": format!("ai fetch: {}", last_err.map(|e| e.to_string()).unwrap_or_default()) }),
    }
}

fn parse_yahoo(from: &Value, symbol: &str, ts: i64) -> Option<Value> {
    let chart = from.get("chart")?;
    if let Some(e) = chart.get("error").and_then(|x| x.as_str()) {
        if !e.is_empty() { return None; }
    }
    let res = chart.get("result")?.as_array()?;
    let mut picked: Option<&Value> = res.first();
    let mut only = res.len() == 1;
    loop {
        let r0 = picked?;
        let meta = r0.get("meta")?;
        let price = meta.get("regularMarketPrice")?.as_f64()?;
        if price > 0.0 {
            let prev = meta.get("chartPreviousClose").and_then(|x| x.as_f64())
                .or_else(|| meta.get("previousClose").and_then(|x| x.as_f64()))
                .unwrap_or(price);
            let name_en = meta.get("shortName").and_then(|x| x.as_str()).or_else(|| meta.get("longName").and_then(|x| x.as_str())).unwrap_or(symbol);
            let currency = meta.get("currency").and_then(|x| x.as_str()).unwrap_or("USD");
            let mut points: Vec<Value> = Vec::new();
            let indicators = r0.get("indicators");
            if let Some(q) = indicators.and_then(|x| x.get("quote")).and_then(|x| x.as_array()).and_then(|q| q.first()) {
                let closes = q.get("close").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                let stamps = r0.get("timestamp").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                let arr = r0.get("close").and_then(|x| x.as_array()).cloned().unwrap_or(closes);
                let src = r0.get("timestamp").and_then(|x| x.as_array()).cloned().unwrap_or(stamps);
                for i in 0..src.len().min(arr.len()) {
                    if let (Some(t), Some(c)) = (src.get(i).and_then(|x| x.as_f64()), arr.get(i).and_then(|x| x.as_f64())) {
                        if c > 0.0 { points.push(json!([t as i64, c])); }
                    }
                }
            } else if let Some(flat) = r0.get("close").and_then(|x| x.as_array()) {
                let stamps = r0.get("timestamp").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                for i in 0..stamps.len().min(flat.len()) {
                    if let (Some(t), Some(c)) = (stamps.get(i).and_then(|x| x.as_f64()), flat.get(i).and_then(|x| x.as_f64())) {
                        if c > 0.0 { points.push(json!([t as i64, c])); }
                    }
                }
            }
            return Some(json!({
                "symbol": symbol,
                "price": price,
                "currency": currency,
                "nameEn": name_en,
                "change": (price - prev),
                "changePct": if prev != 0.0 { (price - prev) / prev * 100.0 } else { 0.0 },
                "prevClose": prev,
                "ts": ts,
                "source": "yahoo",
                "points": points,
            }));
        }
        if only { break; }
        if let Some(next) = res.get(1) { picked = Some(next); only = true; } else { break; }
    }
    None
}

pub async fn yahoo_json(st: &AppState, symbol: &str, range: &str, interval: &str) -> Option<Value> {
    let ts = chrono::Utc::now().timestamp();
    for host in ["query1.finance.yahoo.com", "query2.finance.yahoo.com"] {
        let url = format!(
            "https://{}/v8/finance/chart/{}?range={}&interval={}&includePrePost=false&events=div%2Csplit",
            host, url_encode(symbol), range, interval
        );
        match st.http.get(&url).send().await {
            Ok(r) if r.status().is_success() => {
                if let Ok(j) = r.json::<Value>().await {
                    if let Some(out) = parse_yahoo(&j, symbol, ts) { return Some(out); }
                }
            }
            _ => {}
        }
    }
    None
}

fn ai_creds(_st: &AppState, provider: &str, body: &Value) -> Option<(String, String, String)> {
    let env_base = std::env::var("AINS_AI_BASE").ok();
    let env_key = std::env::var("AINS_AI_KEY").ok();
    let body_base = body.get("base").and_then(|x| x.as_str()).map(String::from);
    let body_key = body.get("key").and_then(|x| x.as_str()).map(String::from);
    let model = body.get("model").and_then(|x| x.as_str()).map(String::from);
    let base = body_base.or(env_base.clone())?;
    let key = body_key.or(env_key).unwrap_or_default();
    let default_model = match provider {
        "deepseek" => "deepseek-chat",
        "openrouter" => "openrouter/auto",
        "ollama" => "llama3.1",
        "opencode" => "deepseek-v4.1-flash",
        _ => "deepseek-chat",
    };
    Some((base, key, model.unwrap_or_else(|| default_model.into())))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_names() {
        assert_eq!(clean_yahoo_name("PTT.BK", "PTT_PTT"), "PTT");
        assert_eq!(clean_yahoo_name("KBANK.BK", "KBANK_KASIKORNBANK"), "KASIKORNBANK");
        assert_eq!(clean_yahoo_name("CPALL.BK", "CPALL_CP ALL"), "CP ALL");
        assert_eq!(clean_yahoo_name("AAPL", "Apple Inc."), "Apple Inc.");
        assert_eq!(clean_yahoo_name("XYZ", "XYZ_XYZ"), "XYZ");
    }

    #[test]
    fn thai_aliases() {
        assert_eq!(thai_alias("TH", "PTT.BK"), Some("ปตท."));
        assert_eq!(thai_alias("TH", "CPALL"), Some("ซีพี ออลล์"));
        assert_eq!(thai_alias("US", "PTT"), None);
    }

    #[test]
    fn parse_yahoo_epoch() {
        let raw = serde_json::json!({
            "chart": { "result": [{ "timestamp": [1798502400, 1798516800],
                "indicators": { "quote": [{ "close": [100.0, 101.0] }] },
                "meta": { "regularMarketPrice": 101.0, "chartPreviousClose": 100.0, "shortName": "TEST CO", "currency": "USD" } }] }
        });
        let out = parse_yahoo(&raw, "T.BK", 11).unwrap();
        assert_eq!(out["points"].as_array().unwrap().len(), 2);
        assert_eq!(out["price"], 101.0);
    }

    #[test]
    fn parse_flat_close() {
        let raw = serde_json::json!({
            "chart": { "result": [{ "timestamp": [1798502400],
                "close": [42.5],
                "meta": { "regularMarketPrice": 42.5, "currency": "EUR" } }] }
        });
        let out = parse_yahoo(&raw, "X.DE", 12).unwrap();
        assert_eq!(out["points"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn parse_null_rejects() {
        let raw = serde_json::json!({
            "chart": { "result": [{ "timestamp": [1798502400],
                "indicators": { "quote": [{ "close": [null] }] },
                "meta": { "regularMarketPrice": 0.0 } }] }
        });
        assert!(parse_yahoo(&raw, "BAD", 13).is_none());
    }
}
