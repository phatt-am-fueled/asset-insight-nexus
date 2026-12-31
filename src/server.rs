use std::collections::HashMap;

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderValue},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};

use crate::cache::{db_path, Store};
use crate::broker;
use crate::{fx, news};

#[derive(Clone)]
pub struct AppState {
    pub store: std::sync::Arc<Store>,
    #[allow(dead_code)]
    pub secret: Option<String>,
    pub http: reqwest::Client,
    /// จำกัดจำนวนงานที่ยิงออกไปพร้อมกัน (กัน rate limit ตอนวิเคราะห์ทั้งพอร์ต)
    pub news_sem: std::sync::Arc<tokio::sync::Semaphore>,
    pub ai_sem: std::sync::Arc<tokio::sync::Semaphore>,
}

async fn health() -> Json<Value> {
    Json(json!({
        "ok": true,
        "service": "asset-insight-rs",
        "time": chrono::Utc::now().timestamp(),
    }))
}

async fn quote(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let sym = q.get("symbol").cloned().unwrap_or_default();
    let mkt = q.get("market").cloned().unwrap_or_default();
    let mode = q.get("mode").cloned().unwrap_or_else(|| "quote".into());
    let tf = q.get("tf").cloned().unwrap_or_default();
    if sym.is_empty() && !mkt.eq_ignore_ascii_case("GOLD") {
        return Json(api_err("symbol required")).into_response();
    }
    let real_mode = mode.clone();
    let key = format!("{}|{}|{}|{}", mkt.to_lowercase(), sym.to_lowercase(), real_mode, tf.to_lowercase());
    let ttl = if !tf.is_empty() {
        if tf == "1h" || tf == "15d" { 120 } else { 900 }
    } else if mode == "quote" { 60 } else { 1800 };
    if let Some(v) = st.store.get_json(&format!("q|{}", key), ttl) {
        return Json(v).into_response();
    }
    let out = if !tf.is_empty() {
        broker::lookup_tf(&st, &sym, &mkt, &tf).await
    } else {
        broker::lookup(&st, &sym, &mkt, &mode).await
    };
    let mut out = out.unwrap_or_else(|| json!({ "error": "no_data" }));
    let ok = out.get("error").is_none();
    if ok {
        if let Some(obj) = out.as_object_mut() {
            obj.insert("cached".into(), json!(false));
            obj.insert("ts".into(), json!(chrono::Utc::now().timestamp()));
        }
        st.store.set_json(&format!("q|{}", key), &out);
    }
    Json(out).into_response()
}

fn api_err(m: impl Into<String>) -> Value {
    json!({ "error": m.into() })
}

async fn news_ep(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let symbol = q.get("symbol").cloned().unwrap_or_default();
    let market = q.get("market").cloned().unwrap_or_default();
    let name = q.get("name").cloned().unwrap_or_default();
    let force = q.get("force").map(|x| x == "1" || x.eq_ignore_ascii_case("true")).unwrap_or(false);
    let limit = q.get("limit").and_then(|x| x.parse::<usize>().ok()).unwrap_or(12).clamp(1, 30);
    let (url, query, market, key) = news::build_params(&symbol, &market, &name).await;
    let ck = format!("n|{}", key);
    if !force {
        if let Some(v) = st.store.get_json(&ck, 600) {
            return Json(v).into_response();
        }
    }
    // cache เก่าไว้อ้างอิง ถ้ายิงต้นทางไม่สำเร็จ
    let stale = st.store.get_json(&ck, 3600 * 24 * 30);
    let body = {
        let _permit = st.news_sem.acquire().await.ok();
        let mut got: Option<String> = None;
        for attempt in 0..2u8 {
            let res = st.http.get(&url).send().await;
            match res {
                Ok(r) if r.status().is_success() => {
                    got = Some(r.text().await.unwrap_or_default());
                    break;
                }
                Ok(r) => {
                    let sc = r.status().as_u16();
                    if attempt == 0 && (sc == 429 || sc >= 500) {
                        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
                        continue;
                    }
                    break;
                }
                Err(_) => {
                    if attempt == 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                        continue;
                    }
                    break;
                }
            }
        }
        got
    };
    let body = match body {
        Some(b) => b,
        None => {
            if let Some(v) = stale {
                return Json(v).into_response();
            }
            return Json(json!({"items": [], "query": query, "error": "news_fetch_failed"})).into_response();
        }
    };
    let kws = news::relevance_keywords(&symbol, &market, &name);
    let max_age = news::news_max_age_days(&market);
    let out = news::parse_rss(&body, &query, limit, &kws, max_age, &symbol, &name);
    if out["items"].as_array().map(|a| !a.is_empty()).unwrap_or(false) {
        st.store.set_json(&ck, &out);
    } else if let Some(v) = stale {
        // หาข่าวใหม่ไม่เจอ (เช่น ข่าวเก่าเกินกำหนด) → ใช้ชุดเดิมแทนหน้าข่าวว่าง
        return Json(v).into_response();
    }
    Json(out).into_response()
}

async fn search_ep(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let query = q.get("q").cloned().unwrap_or_default();
    if query.is_empty() {
        return Json(json!([])).into_response();
    }
    let mut results = broker::search(&st, &query).await;
    // กองทุนรวมไทย: ลอง probe aslan (slug ต้องเป็น A-Z0-9-)
    if results.as_array().map(|a| a.is_empty()).unwrap_or(true) {
        let q2 = query.trim().to_uppercase();
        if q2.len() >= 3 && q2.len() <= 14 && q2.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            if let Some(hit) = crate::funds::fund_probe(&st, &q2).await {
                if hit.get("price").and_then(|x| x.as_f64()).is_some() {
                    results.as_array_mut().map(|a| a.insert(0, hit));
                }
            }
        }
    }
    Json(results).into_response()
}

async fn dashboard(State(st): State<AppState>) -> Response {
    let _ = &st;
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "markets": ["TH", "US", "JP", "CN", "CRYPTO", "GOLD"],
        "fx": fx::default_matrix(),
        "providers": ["yahoo", "binance", "coingecko"],
        "ai": ["deepseek", "openrouter", "ollama"],
    }))
    .into_response()
}

/// POST /api/ai/one — server-side AI (key จาก env หรือ DB)
async fn ai_one(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let provider = body.get("provider").and_then(|x| x.as_str()).unwrap_or("deepseek");
    let form = body.get("form").and_then(|x| x.as_str()).unwrap_or("summary");
    let _permit = st.ai_sem.acquire().await.ok();
    let out = broker::ai_reason(&st, provider, form, &body).await;
    Json(out).into_response()
}

async fn ai_test(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let provider = body.get("provider").and_then(|v| v.as_str()).unwrap_or("deepseek");
    let out = broker::ai_test(&st, provider, &body).await;
    Json(out).into_response()
}

// ---------- auth (accounts stored in SQLite) ----------
fn bearer_token(headers: &axum::http::HeaderMap) -> String {
    let h = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
    h.strip_prefix("Bearer ").or_else(|| h.strip_prefix("bearer ")).unwrap_or("").trim().to_string()
}
fn auth_uid(st: &AppState, headers: &axum::http::HeaderMap) -> i64 {
    let tok = bearer_token(headers);
    if tok.is_empty() { return 0; }
    st.store.session_user(&tok).unwrap_or(0)
}
fn hash_pw(salt: &str, pw: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::digest(format!("{}:{}", salt, pw).as_bytes());
    for _ in 0..20000 {
        let mut d = Sha256::new();
        d.update(&h);
        d.update(salt.as_bytes());
        h = d.finalize();
    }
    hex::encode(h)
}
fn new_token() -> String {
    format!("{:016x}{:016x}", rand::random::<u64>(), rand::random::<u64>())
}
fn new_salt() -> String {
    format!("{:016x}", rand::random::<u64>())
}
async fn auth_register(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let username = body.get("username").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let password = body.get("password").and_then(|x| x.as_str()).unwrap_or("");
    if username.len() < 3 || username.len() > 32 || !username.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-') {
        return Json(json!({ "ok": false, "error": "invalid_username" })).into_response();
    }
    if password.len() < 4 {
        return Json(json!({ "ok": false, "error": "weak_password" })).into_response();
    }
    if st.store.find_user(&username).is_some() {
        return Json(json!({ "ok": false, "error": "username_taken" })).into_response();
    }
    let first = st.store.count_users() == 0;
    let salt = new_salt();
    let hash = hash_pw(&salt, password);
    let uid = match st.store.create_user(&username, &hash, &salt) {
        Ok(id) => id,
        Err(e) => return Json(json!({ "ok": false, "error": format!("db: {}", e) })).into_response(),
    };
    match body.get("migrate") {
        Some(v) if v.as_bool().unwrap_or(false) => {
            if let Some(g) = body.get("guest") {
                let p = json!({
                    "assets": g.get("assets").cloned().unwrap_or(json!([])),
                    "watchlist": g.get("watchlist").cloned().unwrap_or(json!([])),
                    "cashWallets": g.get("cashWallets").cloned().unwrap_or(json!([])),
                });
                st.store.set_portfolio(uid, &p);
            }
        }
        None => { if first { st.store.adopt_legacy(uid); } }
        _ => {}
    }
    let tok = new_token();
    let _ = st.store.create_session(uid, &tok);
    Json(json!({ "ok": true, "token": tok, "user": { "id": uid, "username": username } })).into_response()
}
async fn auth_login(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let username = body.get("username").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let password = body.get("password").and_then(|x| x.as_str()).unwrap_or("");
    let (uid, hash, salt) = match st.store.find_user(&username) {
        Some(x) => x,
        None => return Json(json!({ "ok": false, "error": "invalid_credentials" })).into_response(),
    };
    if hash_pw(&salt, password) != hash {
        return Json(json!({ "ok": false, "error": "invalid_credentials" })).into_response();
    }
    let tok = new_token();
    let _ = st.store.create_session(uid, &tok);
    let uname = st.store.get_user(uid).map(|x| x.1).unwrap_or(username);
    Json(json!({ "ok": true, "token": tok, "user": { "id": uid, "username": uname } })).into_response()
}
async fn auth_logout(State(st): State<AppState>, headers: axum::http::HeaderMap) -> Response {
    let tok = bearer_token(&headers);
    if !tok.is_empty() { st.store.delete_session(&tok); }
    Json(json!({ "ok": true })).into_response()
}
async fn auth_me(State(st): State<AppState>, headers: axum::http::HeaderMap) -> Response {
    let uid = auth_uid(&st, &headers);
    if uid <= 0 { return (axum::http::StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" }))).into_response(); }
    match st.store.get_user(uid) {
        Some((id, username)) => Json(json!({ "ok": true, "user": { "id": id, "username": username } })).into_response(),
        None => (axum::http::StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" }))).into_response(),
    }
}
async fn auth_accounts(State(st): State<AppState>) -> Response {
    let accs: Vec<Value> = st.store.list_users().into_iter().map(|u| json!({ "id": u.get("id"), "username": u.get("username") })).collect();
    Json(json!({ "accounts": accs })).into_response()
}
async fn account_export(State(st): State<AppState>, headers: axum::http::HeaderMap) -> Response {
    let uid = auth_uid(&st, &headers);
    if uid <= 0 { return (axum::http::StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" }))).into_response(); }
    let user = st.store.get_user(uid).map(|(id, u)| json!({ "id": id, "username": u })).unwrap_or(json!({ "id": uid }));
    Json(json!({
        "ok": true,
        "account": user,
        "exported_at": chrono::Utc::now().timestamp(),
        "portfolio": st.store.get_portfolio(uid),
        "ledger": st.store.list_ledger(uid, 100000),
        "history": st.store.list_history(uid, 100000),
        "analytics": st.store.list_all_analysis(uid),
    })).into_response()
}

// ---------- portfolio history ----------
async fn history_get(State(st): State<AppState>, headers: axum::http::HeaderMap) -> Response {
    let uid = auth_uid(&st, &headers);
    let key = if uid > 0 { uid } else { 0 };
    Json(json!({ "snapshots": st.store.list_history(key, 5000) })).into_response()
}
async fn history_post(State(st): State<AppState>, headers: axum::http::HeaderMap, Json(body): Json<Value>) -> Response {
    let uid = auth_uid(&st, &headers);
    let key = if uid > 0 { uid } else { 0 };
    let value = body.get("value").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let cost = body.get("cost").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let cash = body.get("cash").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let realized = body.get("realized").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let day = body.get("day").and_then(|x| x.as_str()).map(|x| x.to_string())
        .unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());
    st.store.upsert_history(key, &day, value, cost, cash, realized);
    Json(json!({ "ok": true, "day": day })).into_response()
}

// ---------- portfolio ----------
async fn portfolio_get(State(st): State<AppState>, headers: axum::http::HeaderMap) -> Response {
    let uid = auth_uid(&st, &headers);
    match st.store.get_portfolio(uid) {
        Some(p) => Json(p).into_response(),
        None => Json(json!({ "assets": [], "watchlist": [] })).into_response(),
    }
}
async fn portfolio_post(State(st): State<AppState>, headers: axum::http::HeaderMap, Json(body): Json<Value>) -> Response {
    let uid = auth_uid(&st, &headers);
    st.store.set_portfolio(uid, &body);
    Json(json!({ "ok": true })).into_response()
}
// ---------- analysis ----------
async fn analysis_post(State(st): State<AppState>, headers: axum::http::HeaderMap, Json(body): Json<Value>) -> Response {
    let uid = auth_uid(&st, &headers);
    let symbol = body.get("symbol").and_then(|x| x.as_str()).unwrap_or("");
    let market = body.get("market").and_then(|x| x.as_str()).unwrap_or("US");
    let kind = body.get("kind").and_then(|x| x.as_str()).unwrap_or("summary");
    let payload = body.get("payload").cloned().unwrap_or(json!({}));
    if symbol.is_empty() {
        return Json(api_err("symbol required")).into_response();
    }
    match st.store.push_analysis(uid, symbol, market, kind, &payload) {
        Ok(id) => Json(json!({ "ok": true, "id": id })).into_response(),
        Err(e) => Json(api_err(format!("db: {}", e))).into_response(),
    }
}
async fn fundctx_ep(State(st): State<AppState>, Path(symbol): Path<String>) -> Response {
    let out = crate::funds::fund_ctx(&st, &symbol).await;
    Json(out).into_response()
}

async fn analysis_delete(State(st): State<AppState>, headers: axum::http::HeaderMap, Path(id): Path<i64>) -> Response {
    let uid = auth_uid(&st, &headers);
    match st.store.delete_analysis(uid, id) {
        Ok(_) => Json(json!({"ok": true})).into_response(),
        Err(e) => Json(api_err(format!("db: {}", e))).into_response(),
    }
}

// ---------- ledger (cash flow history) ----------
async fn ledger_get(State(st): State<AppState>, headers: axum::http::HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let uid = auth_uid(&st, &headers);
    let limit = q.get("limit").and_then(|x| x.parse::<i64>().ok()).unwrap_or(100).clamp(1, 500);
    Json(st.store.list_ledger(uid, limit)).into_response()
}
async fn ledger_post(State(st): State<AppState>, headers: axum::http::HeaderMap, Json(body): Json<Value>) -> Response {
    let uid = auth_uid(&st, &headers);
    let kind = body.get("kind").and_then(|x| x.as_str()).unwrap_or("other");
    let symbol = body.get("symbol").and_then(|x| x.as_str());
    let market = body.get("market").and_then(|x| x.as_str());
    let ccy = body.get("ccy").and_then(|x| x.as_str()).unwrap_or("THB");
    let amount = body.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let amount_thb = body.get("amount_thb").and_then(|x| x.as_f64()).unwrap_or(amount);
    let wallet_id = body.get("wallet_id").and_then(|x| x.as_str());
    let ref_s = body.get("ref").and_then(|x| x.as_str());
    let note = body.get("note").and_then(|x| x.as_str());
    let meta = body.get("meta");
    // กันบันทึกซ้ำรายการเดิม (เช่น รับปันผลซ้ำ)
    if let Some(r) = ref_s {
        let exists = st.store.list_ledger(uid, 500).iter().any(|x| x.get("ref").and_then(|v| v.as_str()) == Some(r));
        if exists { return Json(json!({"ok": false, "error": "already_recorded"})).into_response(); }
    }
    match st.store.push_ledger(uid, kind, symbol, market, ccy, amount, amount_thb, wallet_id, ref_s, note, meta) {
        Ok(id) => Json(json!({"ok": true, "id": id})).into_response(),
        Err(e) => Json(api_err(format!("db: {}", e))).into_response(),
    }
}
async fn ledger_delete(State(st): State<AppState>, headers: axum::http::HeaderMap, Path(id): Path<i64>) -> Response {
    let uid = auth_uid(&st, &headers);
    match st.store.delete_ledger(uid, id) {
        Ok(_) => Json(json!({"ok": true})).into_response(),
        Err(e) => Json(api_err(format!("db: {}", e))).into_response(),
    }
}

async fn analysis_get(State(st): State<AppState>, headers: axum::http::HeaderMap) -> Response {
    let uid = auth_uid(&st, &headers);
    Json(st.store.list_all_analysis(uid)).into_response()
}
async fn analysis_by_symbol(
    State(st): State<AppState>,
    headers: axum::http::HeaderMap,
    axum::extract::Path((symbol, market)): axum::extract::Path<(String, String)>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let uid = auth_uid(&st, &headers);
    let kind = q.get("kind").map(|x| x.as_str());
    let limit = q.get("limit").and_then(|x| x.parse::<i64>().ok()).unwrap_or(50);
    Json(st.store.list_analysis(uid, &symbol, &market, kind, limit)).into_response()
}
async fn analysis_latest_get(State(st): State<AppState>, headers: axum::http::HeaderMap) -> Response {
    let uid = auth_uid(&st, &headers);
    Json(st.store.latest_summaries(uid, 50)).into_response()
}
// ---------- summary (portfolio-wide, via server-side AI) ----------
async fn summary_post(State(st): State<AppState>, headers: axum::http::HeaderMap, Json(body): Json<Value>) -> Response {
    let uid = auth_uid(&st, &headers);
    let prompt = body.get("prompt").and_then(|x| x.as_str()).unwrap_or("");
    let provider = body.get("provider").and_then(|x| x.as_str()).unwrap_or("deepseek");
    if prompt.is_empty() {
        return Json(api_err("prompt required")).into_response();
    }
    let out = broker::ai_reason(&st, provider, "summary", &body).await;
    let ok = out.get("error").is_none();
    if ok {
        let _ = st.store.push_analysis(uid, "ALL", "ALL", "portfolio_summary", &out);
    }
    Json(out).into_response()
}
async fn summary_latest_get(State(st): State<AppState>, headers: axum::http::HeaderMap) -> Response {
    let uid = auth_uid(&st, &headers);
    Json(st.store.list_analysis(uid, "ALL", "ALL", Some("portfolio_summary"), 20)).into_response()
}

// ---------- dividends ----------
async fn divs_get(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let symbol = q.get("symbol").cloned().unwrap_or_default();
    let market = q.get("market").cloned().unwrap_or_default();
    Json(st.store.list_divs(&symbol, &market)).into_response()
}

async fn divs_by_symbol(State(st): State<AppState>, Path((symbol, market)): Path<(String, String)>) -> Response {
    Json(st.store.list_divs(&symbol, &market)).into_response()
}

async fn divs_post(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let symbol = body.get("symbol").and_then(|x| x.as_str()).unwrap_or("");
    let market = body.get("market").and_then(|x| x.as_str()).unwrap_or("US");
    if symbol.is_empty() {
        return Json(api_err("symbol required")).into_response();
    }
    let ex = body.get("ex_date").and_then(|x| x.as_i64());
    let pay = body.get("pay_date").and_then(|x| x.as_i64());
    let amount = body.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let ccy = body.get("ccy").and_then(|x| x.as_str()).unwrap_or("THB");
    let source = body.get("source").and_then(|x| x.as_str()).unwrap_or("manual");
    let note = body.get("note").and_then(|x| x.as_str());
    match st.store.push_div(symbol, market, ex, pay, amount, ccy, source, note) {
        Ok(id) => Json(json!({"ok": true, "id": id})).into_response(),
        Err(e) => Json(api_err(format!("db: {}", e))).into_response(),
    }
}

async fn divs_refresh(State(st): State<AppState>, Path((symbol, market)): Path<(String, String)>) -> Response {
    if market.eq_ignore_ascii_case("GOLD") || market.eq_ignore_ascii_case("FUND") {
        return Json(json!({"ok": false, "note": "กองทุนไทยดึงปันผลอัตโนมัติไม่ได้ — เพิ่มมือได้"})).into_response();
    }
    let (ysym, _) = crate::broker::normalize_symbol(&market, &symbol);
    if let Ok(_) = crate::cache::Store::clear_yahoo_divs(&st.store, &symbol, &market) { }
    let period1 = chrono::Utc::now().timestamp() - 5 * 365 * 86400;
    let divs = crate::funds::yahoo_divs(&st, &ysym, period1).await;
    if divs.is_empty() {
        return Json(json!({"ok": true, "count": 0, "note": "ไม่พบปันผลใน Yahoo (5 ปีล่าสุด)"})).into_response();
    }
    let mut n = 0;
    for d in divs {
        let ex = d.get("ex_date").and_then(|x| x.as_i64());
        let pay = d.get("pay_date").and_then(|x| x.as_i64());
        let amt = d.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
        if st.store.push_div(&symbol, &market, ex, pay, amt, "xchg", "yahoo", None).is_ok() { n += 1; }
    }
    Json(json!({"ok": true, "count": n, "source": "yahoo"})).into_response()
}

async fn divs_forecast(State(st): State<AppState>, Path((symbol, market)): Path<(String, String)>) -> Response {
    let divs = st.store.list_divs(&symbol, &market);
    if divs.is_empty() && !market.eq_ignore_ascii_case("FUND") && !market.eq_ignore_ascii_case("GOLD") {
        let (ysym, _) = crate::broker::normalize_symbol(&market, &symbol);
        let period1 = chrono::Utc::now().timestamp() - 5 * 365 * 86400;
        let divs2 = crate::funds::yahoo_divs(&st, &ysym, period1).await;
        if divs2.is_empty() {
            return Json(json!({"found": false, "note": "ไม่พบประวัติปันผล (Yahoo 5 ปี)"})).into_response();
        }
        let fc = crate::funds::forecast_next(&symbol, &divs2);
        let mut out = fc;
        out["found"] = json!(true);
        out["history"] = json!(divs2.iter().take(8).collect::<Vec<_>>());
        return Json(out).into_response();
    }
    if divs.is_empty() {
        return Json(json!({"found": false, "note": "ยังไม่มีประวัติปันผล — เพิ่มมือได้"})).into_response();
    }
    let fc = crate::funds::forecast_next(&symbol, &divs);
    let mut out = fc;
    out["found"] = json!(true);
    out["history"] = json!(divs.iter().take(10).collect::<Vec<_>>());
    Json(out).into_response()
}

async fn divs_update(State(st): State<AppState>, Path(id): Path<i64>, Json(body): Json<Value>) -> Response {
    let ex = body.get("ex_date").and_then(|x| x.as_i64());
    let pay = body.get("pay_date").and_then(|x| x.as_i64());
    let amount = body.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let ccy = body.get("ccy").and_then(|x| x.as_str()).unwrap_or("THB");
    let note = body.get("note").and_then(|x| x.as_str());
    match st.store.update_div(id, ex, pay, amount, ccy, note) {
        Ok(_) => Json(json!({"ok": true})).into_response(),
        Err(e) => Json(api_err(format!("db: {}", e))).into_response(),
    }
}

async fn divs_delete(State(st): State<AppState>, Path(id): Path<i64>) -> Response {
    match st.store.delete_div(id) {
        Ok(_) => Json(json!({"ok": true})).into_response(),
        Err(e) => Json(api_err(format!("db: {}", e))).into_response(),
    }
}

// AI ช่วยหาปันผล: LLM ตอบ JSON → dedupe → save source=ai
async fn divs_ai_find(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let symbol = body.get("symbol").and_then(|x| x.as_str()).unwrap_or("");
    let market = body.get("market").and_then(|x| x.as_str()).unwrap_or("US");
    let name = body.get("name").and_then(|x| x.as_str()).unwrap_or(symbol).to_string();
    if symbol.is_empty() {
        return Json(api_err("symbol required")).into_response();
    }
    let base = body.get("base").and_then(|x| x.as_str()).unwrap_or("");
    let key = body.get("key").and_then(|x| x.as_str()).unwrap_or("");
    let model = body.get("model").and_then(|x| x.as_str()).unwrap_or("");
    let (meta, divs) = crate::divai::ai_find_divs(&st, symbol, market, &name, base, key, model).await;
    if meta.get("ok").and_then(|x| x.as_bool()).unwrap_or(false) {
        let existing = st.store.list_divs(symbol, market);
        let mut added = 0; let mut skipped = 0;
        for d in &divs {
            let ex = d.get("ex_date").and_then(|x| x.as_i64()).unwrap_or(0);
            if existing.iter().any(|r| r.get("ex_date").and_then(|x| x.as_i64()) == Some(ex)) { skipped += 1; continue; }
            let pay = d.get("pay_date").and_then(|x| x.as_i64());
            let amount = d.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let ccy = d.get("ccy").and_then(|x| x.as_str()).unwrap_or("USD");
            let note = d.get("note").and_then(|x| x.as_str());
            if st.store.push_div(symbol, market, Some(ex), pay, amount, ccy, "ai", note).is_ok() { added += 1; } else { skipped += 1; }
        }
        let mut out = meta;
        out["added"] = json!(added);
        out["skipped"] = json!(skipped);
        Json(out).into_response()
    } else {
        Json(meta).into_response()
    }
}

// ---------- db stats / dump ----------
async fn db_stats(State(st): State<AppState>) -> Response {
    Json(st.store.stats()).into_response()
}
async fn db_import(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    match st.store.import_dump(&body) {
        Ok((a, d, l)) => Json(json!({"ok": true, "analytics": a, "dividends": d, "ledger": l})).into_response(),
        Err(e) => Json(api_err(format!("import: {}", e))).into_response(),
    }
}
async fn db_backup(State(st): State<AppState>) -> Response {
    let dest = std::env::var("AINS_DATA").unwrap_or_else(|_| "/app/data/ain.db".to_string());
    let dir = std::path::Path::new(&dest).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| std::path::PathBuf::from("/app/data"));
    let out = dir.join("ain-snapshot.db");
    let out_s = out.to_string_lossy().to_string();
    match st.store.vacuum_into(&out_s) {
        Ok(_) => Json(json!({"ok": true, "path": out_s, "size": std::fs::metadata(&out_s).map(|m| m.len()).unwrap_or(0)})).into_response(),
        Err(e) => Json(api_err(format!("backup: {}", e))).into_response(),
    }
}
async fn db_dump(State(st): State<AppState>) -> Response {
    let body = st.store.dump().to_string();
    (
        [(axum::http::header::CONTENT_TYPE, "application/json; charset=utf-8"), (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"ain-dump.json\"")],
        body,
    ).into_response()
}

// ---------- AI model lists ----------
async fn ai_models(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let body = json!({
        "provider": q.get("provider").cloned().unwrap_or_default(),
        "base": q.get("base").cloned().unwrap_or_default(),
        "key": q.get("key").cloned().unwrap_or_default(),
    });
    ai_models_common(&st, &body).await
}

async fn ai_models_post(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    ai_models_common(&st, &body).await
}

/// ค้นรายการ model: 1) ยิง {base}/models ของ provider จริง (ต้องรู้ base; key ถ้ามี) → live
/// 2) ไม่ได้/ไม่รู้ base → ใช้รายการ static ที่ معرفไว้
async fn ai_models_common(st: &AppState, body: &Value) -> Response {
    let provider = body.get("provider").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
    let base = body.get("base").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let key = body.get("key").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();

    // ---- 1) LIVE: provider's own /models endpoint ----
    let list_url = if base.contains("opencode.ai") {
        "https://opencode.ai/inference/v1/models".to_string()
    } else if !base.is_empty() {
        format!("{}/models", base.trim_end_matches('/'))
    } else { String::new() };
    if !list_url.is_empty() {
        let mut req = st.http.get(&list_url);
        if !key.is_empty() && !list_url.contains("opencode.ai") {
            req = req.header("Authorization", format!("Bearer {}", key));
        }
        if let Ok(r) = req.send().await {
            if r.status().is_success() {
                if let Ok(j) = r.json::<Value>().await {
                    let mut models: Vec<Value> = Vec::new();
                    let is_opencode = list_url.contains("opencode.ai");
                    if let Some(arr) = j.get("data").and_then(|x| x.as_array()) {
                        for m in arr {
                            let id = m.get("id").and_then(|x| x.as_str()).unwrap_or("");
                            if id.is_empty() { continue; }
                            if is_opencode {
                                let api_ok = m.get("recommended_api").and_then(|x| x.as_str()).map(|a| a == "chat-completions").unwrap_or(false)
                                    || m.get("api").and_then(|x| x.get("chat-completions")).is_some();
                                if !api_ok { continue; }
                            }
                            let name = m.get("name").and_then(|x| x.as_str()).unwrap_or(id);
                            models.push(json!({"id": id, "name": name, "free": id.ends_with("-free")}));
                        }
                    } else if let Some(arr) = j.get("models").and_then(|x| x.as_array()) {
                        for m in arr {
                            let id = m.get("id").or_else(|| m.get("name")).or_else(|| m.get("model")).and_then(|x| x.as_str()).unwrap_or("");
                            if id.is_empty() { continue; }
                            let name = m.get("name").and_then(|x| x.as_str()).unwrap_or(id);
                            models.push(json!({"id": id, "name": name}));
                        }
                    }
                    if !models.is_empty() {
                        return Json(json!({"provider": provider, "models": models, "source": "live"})).into_response();
                    }
                }
            }
        }
    }

    // ---- 2) fallback: curated static list ----
    let static_list: Vec<Value> = match provider.as_str() {
        "deepseek" => vec![json!({"id":"deepseek-chat","name":"DeepSeek Chat"}), json!({"id":"deepseek-reasoner","name":"DeepSeek Reasoner"})],
        "openrouter" => vec![
            json!({"id":"openrouter/auto","name":"OpenRouter Auto"}),
            json!({"id":"deepseek/deepseek-chat","name":"DeepSeek Chat (via OR)"}),
            json!({"id":"openai/gpt-4o-mini","name":"GPT-4o mini"}),
            json!({"id":"anthropic/claude-3.5-sonnet","name":"Claude 3.5 Sonnet"}),
            json!({"id":"google/gemini-2.0-flash-001","name":"Gemini 2.0 Flash"}),
        ],
        "ollama" => vec![
            json!({"id":"llama3.1","name":"Llama 3.1"}),
            json!({"id":"qwen2.5","name":"Qwen 2.5"}),
            json!({"id":"mistral","name":"Mistral"}),
            json!({"id":"gemma2","name":"Gemma 2"}),
            json!({"id":"deepseek-r1","name":"DeepSeek R1 (local)"}),
        ],
        _ => vec![],
    };
    Json(json!({"provider": provider, "models": static_list, "source": "static"})).into_response()
}

pub fn build_app(secret: Option<String>) -> Router {
    let store = Store::open(db_path().to_str().unwrap()).expect("open sqlite");
    let http = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("build client");
    let state = AppState {
        store: std::sync::Arc::new(store),
        secret,
        http,
        news_sem: std::sync::Arc::new(tokio::sync::Semaphore::new(3)),
        ai_sem: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
    };
    let web_root = std::env::var("AINS_WEB").unwrap_or_else(|_| "web".into());

    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/register", post(auth_register))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/auth/me", get(auth_me))
        .route("/api/auth/accounts", get(auth_accounts))
        .route("/api/account/export", get(account_export))
        .route("/api/history", get(history_get).post(history_post))
        .route("/api/quote", get(quote))
        .route("/api/news", get(news_ep))
        .route("/api/search", get(search_ep))
        .route("/api/dashboard", get(dashboard))
        .route("/api/ai/one", post(ai_one))
        .route("/api/ai/test", post(ai_test))
        .route("/api/portfolio", get(portfolio_get).post(portfolio_post))
        .route("/api/analysis", get(analysis_get).post(analysis_post))
        .route("/api/analysis/latest", get(analysis_latest_get))
        .route("/api/analysis/:symbol/:market", get(analysis_by_symbol))
        .route("/api/analysis/:id", axum::routing::delete(analysis_delete))
        .route("/api/ledger", get(ledger_get).post(ledger_post))
        .route("/api/fundctx/:symbol", get(fundctx_ep))
        .route("/api/ledger/:id", axum::routing::delete(ledger_delete))
        .route("/api/summary", post(summary_post))
        .route("/api/summary/latest", get(summary_latest_get))
        .route("/api/db/stats", get(db_stats))
        .route("/api/db/dump", get(db_dump))
        .route("/api/db/backup", axum::routing::post(db_backup))
        .route("/api/db/import", axum::routing::post(db_import))
        .route("/api/ai/models", get(ai_models).post(ai_models_post))
        .route("/api/divs", get(divs_get).post(divs_post))
        .route("/api/divs/:symbol/:market", get(divs_by_symbol))
        .route("/api/divs/:symbol/:market/refresh", get(divs_refresh))
        .route("/api/divs/:symbol/:market/forecast", get(divs_forecast))
        .route("/api/divs/ai-find", post(divs_ai_find))
        .route("/api/divs/:id", axum::routing::delete(divs_delete).put(divs_update));

    Router::new()
        .merge(api)
        .nest_service("/", tower_http::services::ServeDir::new(&web_root).append_index_html_on_directories(true))
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache, must-revalidate"),
        ))
        .with_state(state)
}
