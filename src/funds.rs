use serde_json::{json, Value};

use crate::broker;
use crate::server::AppState;

/* Thai mutual funds (aslan) + dividend feed (Yahoo) + forecast */

pub async fn fund_probe(st: &AppState, slug: &str) -> Option<Value> {
    let url = format!("https://aslan.ai/api/chart/{}?range=6m", slug);
    let r = st.http.get(&url).send().await.ok()?;
    if !r.status().is_success() { return None; }
    let j: Value = r.json().await.ok()?;
    let arr = j.as_array()?;
    let last = arr.last()?;
    let price = last.get("close")?.as_f64()?;
    let name = fund_name_pub(st, slug).await.unwrap_or_else(|| slug.to_string());
    Some(json!({
        "symbol": slug,
        "name": name,
        "price": price,
        "currency": "THB",
        "source": "aslan",
        "market": "FUND",
        "exchange": "กองทุนรวมไทย",
        "type": "fund",
        "ts": last.get("time").and_then(|x| x.as_i64()).unwrap_or(0),
    }))
}

pub async fn fund_name_pub(st: &AppState, slug: &str) -> Option<String> { inner_fund_name(st, slug).await }

async fn inner_fund_name(st: &AppState, slug: &str) -> Option<String> {
    let r = st.http.get(&format!("https://aslan.ai/stock/{}", slug)).send().await.ok()?;
    if !r.status().is_success() { return None; }
    let h = r.text().await.ok()?;
    let tag = "sk-sticky-name>";
    // ไล่จากท้ายสุด (ในหน้า HTML มี CSS ที่เขียน .sk-sticky-name { ... } ด้วย — ต้องเอา occurrence ที่ตามด้วยชื่อจริง)
    let mut best: Option<String> = None;
    let mut idx = 0;
    while let Some(i) = h[idx..].find(tag) {
        let abs = idx + i;
        let rest = &h[abs + tag.len()..];
        if let Some(end) = rest.find('<') {
            let raw = html_decode(&rest[..end]).trim().to_string();
            if !raw.is_empty() && raw.len() <= 120 && !raw.contains('{') && !raw.contains('}') {
                best = Some(raw);
            }
        }
        idx = abs + tag.len();
    }
    Some(best.unwrap_or_else(|| slug.to_string()))
}

fn html_decode(s: &str) -> String {
    let mut out = s.to_string();
    let quote_c = char::from_u32(34).unwrap().to_string();
    let apos_c = char::from_u32(39).unwrap().to_string();
    for (from, to) in [
        ("&amp;".to_string(), "&".to_string()),
        ("&lt;".to_string(), "<".to_string()),
        ("&gt;".to_string(), ">".to_string()),
        ("&quot;".to_string(), quote_c),
        ("&#39;".to_string(), apos_c),
        ("&#43;".to_string(), "+".to_string()),
    ] {
        out = out.replace(&from, &to);
    }
    out
}

pub async fn fund_points(st: &AppState, slug: &str, range: &str) -> Vec<Value> {
    let url = format!("https://aslan.ai/api/chart/{}?range={}", slug, range);
    match st.http.get(&url).send().await {
        Ok(r) if r.status().is_success() => {
            if let Ok(j) = r.json::<Value>().await {
                if let Some(arr) = j.as_array() {
                    return arr.iter().filter_map(|x| {
                        let t = x.get("time").and_then(|v| v.as_i64())?;
                        let c = x.get("close").and_then(|v| v.as_f64())?;
                        Some(json!([t, c]))
                    }).collect();
                }
            }
            vec![]
        }
        _ => vec![],
    }
}

pub async fn yahoo_divs(st: &AppState, ysym: &str, period1: i64) -> Vec<Value> {
    let now = chrono::Utc::now().timestamp();
    let url = format!(
        "https://query1.finance.yahoo.com/v8/finance/chart/{}?range=5y&interval=3mo&includePrePost=false&events=div%2Csplit&period1={}&period2={}",
        broker::url_encode(ysym), period1, now
    );
    if let Ok(r) = st.http.get(&url).send().await {
        if r.status().is_success() {
            if let Ok(j) = r.json::<Value>().await {
                if let Some(events) = j.pointer("/chart/result/0/events") {
                    if let Some(divs) = events.get("dividends").and_then(|x| x.as_object()) {
                        let mut out: Vec<Value> = divs.iter().filter_map(|(k, v)| {
                            let ts: i64 = k.parse().ok()?;
                            let amount = v.get("amount").and_then(|x| x.as_f64())?;
                            let date = v.get("date").and_then(|x| x.as_i64()).unwrap_or(ts);
                            Some(json!({ "ex_date": ts, "pay_date": date, "amount": amount, "source": "yahoo" }))
                        }).collect();
                        out.sort_by(|a, b| a["ex_date"].as_i64().cmp(&b["ex_date"].as_i64()));
                        return out;
                    }
                }
            }
        }
    }
    vec![]
}

fn day_of(ts: i64) -> u32 {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| d.format("%d").to_string().parse::<u32>().unwrap_or(15))
        .unwrap_or(15)
}

pub fn forecast_next(symbol: &str, divs: &[Value]) -> Value {
    let now = chrono::Utc::now().timestamp();
    let mut exs: Vec<i64> = divs.iter().filter_map(|d| d.get("ex_date").and_then(|x| x.as_i64())).collect();
    exs.sort_unstable();
    exs.retain(|t| *t <= now);
    let amounts: Vec<f64> = divs.iter().filter_map(|d| d.get("amount").and_then(|x| x.as_f64())).filter(|a| *a > 0.0).collect();
    let avg_amt = if amounts.is_empty() { 0.0 } else { amounts.iter().sum::<f64>() / amounts.len() as f64 };
    let days: Vec<u32> = exs.iter().map(|t| day_of(*t)).collect();
    let med_day = if days.is_empty() { 15 } else { days[days.len() / 2] };
    let gap = if exs.len() >= 2 {
        let n = exs.len();
        (exs[n - 1] - exs[n - 2]) as f64 / 86400.0
    } else { 90.0 };
    let gap = gap.clamp(14.0, 365.0);
    let last = exs.last().copied();
    let step = (gap * 86400.0) as i64;
    let mut next_ex = last.map(|l| l + step).unwrap_or(now + 30 * 86400);
    // roll forward past dates (monthly cadence that skipped a month still lands in the future)
    let mut guard = 0;
    while next_ex < now && guard < 400 { next_ex += step.max(86400); guard += 1; }
    // average pay lag from history (pay_date - ex_date), default 7 days
    let mut lags: Vec<f64> = divs.iter().filter_map(|d| {
        let ex = d.get("ex_date").and_then(|x| x.as_i64())?;
        let pay = d.get("pay_date").and_then(|x| x.as_i64())?;
        if pay > ex { Some((pay - ex) as f64 / 86400.0) } else { None }
    }).collect();
    lags.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let pay_lag = if lags.is_empty() { 7.0 } else { lags[lags.len() / 2].clamp(0.0, 60.0) };
    let next_pay = next_ex + (pay_lag * 86400.0) as i64;
    let _ = med_day;
    json!({
        "symbol": symbol,
        "next_ex_date": next_ex,
        "next_pay_date": next_pay,
        "interval_days": (gap.round() as i64),
        "pay_lag_days": pay_lag.round() as i64,
        "avg_amount": (avg_amt * 10000.0).round() / 10000.0,
        "confidence": if exs.len() >= 2 { "high" } else if !exs.is_empty() { "medium" } else { "unknown" },
        "basis": "history-gap",
        "history_count": exs.len(),
    })
}

/// บริบทกองทุนแม่ (เช่น KT-JEPQ → JEPQ): ราคา/ชื่อ/ผลตอบแทนปันผลย้อนหลัง 12 เดือน + ผลกระทบ FX (USDTHB)
pub async fn fund_ctx(st: &AppState, slug: &str) -> Value {
    let key = format!("fundctx|{}", slug.to_uppercase());
    if let Some(v) = st.store.get_json(&key, 6 * 3600) { return v; }
    let parent = slug.rsplit('-').next().unwrap_or(slug).to_uppercase();
    let now = chrono::Utc::now().timestamp();
    let mut out = json!({ "symbol": slug.to_uppercase(), "parent": parent, "found": false, "ts": now });
    let mut ccy = "USD".to_string();
    let mut y_sum = 0.0f64;
    let mut y_count = 0usize;
    let url = format!(
        "https://query2.finance.yahoo.com/v8/finance/chart/{}?range=1y&interval=1mo&events=div",
        broker::url_encode(&parent)
    );
    if let Ok(r) = st.http.get(&url).send().await {
        if r.status().is_success() {
            if let Ok(j) = r.json::<Value>().await {
                if let Some(r0) = j.pointer("/chart/result/0") {
                    let meta = r0.get("meta");
                    let px = meta.and_then(|m| m.get("regularMarketPrice")).and_then(|x| x.as_f64()).unwrap_or(0.0);
                    ccy = meta.and_then(|m| m.get("currency")).and_then(|x| x.as_str()).unwrap_or("USD").to_string();
                    let nm = meta.and_then(|m| m.get("shortName").or_else(|| m.get("longName"))).and_then(|x| x.as_str()).unwrap_or(&parent).to_string();
                    let prev = meta.and_then(|m| m.get("chartPreviousClose").or_else(|| m.get("previousClose"))).and_then(|x| x.as_f64()).unwrap_or(0.0);
                    let chg = if prev > 0.0 { (px - prev) / prev * 100.0 } else { 0.0 };
                    if let Some(divs) = r0.pointer("/events/dividends").and_then(|x| x.as_object()) {
                        for (_k, v) in divs {
                            let d = v.get("date").and_then(|x| x.as_i64()).unwrap_or(0);
                            let a = v.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
                            if d >= now - 365 * 86400 && a > 0.0 { y_sum += a; y_count += 1; }
                        }
                    }
                    if px > 0.0 {
                        out["found"] = json!(true);
                        out["parentPrice"] = json!((px * 10000.0).round() / 10000.0);
                        out["parentCcy"] = json!(ccy);
                        out["parentName"] = json!(nm);
                        out["parentChangePct"] = json!((chg * 100.0).round() / 100.0);
                        if y_count > 0 {
                            out["yieldTtmPct"] = json!(((y_sum / px * 100.0) * 100.0).round() / 100.0);
                            out["divSum12m"] = json!((y_sum * 10000.0).round() / 10000.0);
                            out["divCount12m"] = json!(y_count);
                        }
                    }
                }
            }
        }
    }
    if let Some(f) = fx_impact(st, &ccy).await { out["fx"] = f; }
    if out["found"].as_bool() == Some(true) || out.get("fx").is_some() {
        st.store.set_json(&key, &out);
    }
    out
}

async fn binance_closes(st: &AppState, symbol: &str, interval: &str, limit: u32) -> Vec<f64> {
    let url = format!(
        "https://api.binance.com/api/v3/klines?symbol={}&interval={}&limit={}",
        symbol, interval, limit
    );
    let mut out = Vec::new();
    if let Ok(r) = st.http.get(&url).send().await {
        if r.status().is_success() {
            if let Ok(j) = r.json::<Value>().await {
                if let Some(arr) = j.as_array() {
                    for k in arr {
                        if let Some(c) = k.as_array().and_then(|a| a.get(4)).and_then(|x| x.as_str()).and_then(|s| s.parse::<f64>().ok()) {
                            if c > 0.0 { out.push(c); }
                        }
                    }
                }
            }
        }
    }
    out
}

/// ผลกระทบ FX ต่อผู้ถือในไทย: เงินบาทอ่อน → มูลค่า THB ของสินทรัพย์ USD สูงขึ้น
async fn fx_impact(st: &AppState, ccy: &str) -> Option<Value> {
    if ccy.eq_ignore_ascii_case("THB") { return None; }
    if !ccy.eq_ignore_ascii_case("USD") {
        // สกุลอื่น: ใช้เรตคงที่จาก fx module และไม่มีซีรีส์ تغییر
        let (rate, _) = crate::fx::resolve_ccy(ccy);
        return Some(json!({ "code": ccy.to_uppercase(), "rate": rate, "change1mPct": null, "change3mPct": null, "source": "static" }));
    }
    let d = binance_closes(st, "USDTTHB", "1d", 90).await;
    let w = binance_closes(st, "USDTTHB", "1w", 16).await;
    if d.is_empty() && w.is_empty() { return None; }
    let last = d.last().or_else(|| w.last()).copied()?;
    let chg1 = if d.len() > 30 { Some(((last / d[d.len() - 31] - 1.0) * 100.0 * 100.0).round() / 100.0) }
        else if d.len() > 2 { Some(((last / d[0] - 1.0) * 100.0 * 100.0).round() / 100.0) } else { None };
    let chg3 = if w.len() > 13 { Some(((last / w[w.len() - 14] - 1.0) * 100.0 * 100.0).round() / 100.0) }
        else if w.len() > 2 { Some(((last / w[0] - 1.0) * 100.0 * 100.0).round() / 100.0) } else { None };
    Some(json!({
        "code": "USD", "rate": (last * 10000.0).round() / 10000.0,
        "change1mPct": chg1, "change3mPct": chg3, "source": "binance",
    }))
}
