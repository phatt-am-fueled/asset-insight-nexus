use serde_json::{json, Value};

/// ใช้ LLM หาประวัติปันผล — คืน (meta, normalized_divs)
pub async fn ai_find_divs(st: &crate::server::AppState, symbol: &str, market: &str, name: &str, base_override: &str, key_override: &str, model_override: &str) -> (Value, Vec<Value>) {
    let (base, key, model) = if !base_override.trim().is_empty() {
        (base_override.to_string(), key_override.to_string(), model_override.to_string())
    } else {
        match std::env::var("AINS_AI_BASE").ok() {
            Some(b) => (
                b,
                std::env::var("AINS_AI_KEY").unwrap_or_default(),
                std::env::var("AINS_AI_MODEL").unwrap_or_else(|_| "deepseek-chat".into()),
            ),
            None => return (json!({"ok": false, "error": "ยังไม่ได้ตั้งค่า AI (ใส่ base/key ในหน้า ตั้งค่า หรือ env AINS_AI_BASE)"}), vec![]),
        }
    };
    let year = chrono::Utc::now().date_naive().format("%Y").to_string().parse::<i32>().unwrap_or(2026);
    let prompt = format!(
        r#"สินทรัพย์: {name} ({symbol}) ตลาด: {market}
ค้นหรือนึกถึงประวัติการจ่ายเงินปันผล (dividend) ของสินทรัพย์นี้ที่รู้จักหรือเป็นที่ทราบกันโดยทั่วไป
ตอบเป็น JSON บริสุทธิ์เท่านั้น (ห้ามมีข้อความอื่นนอก JSON) ตามโครงสร้างนี้:
{{"dividends":[{{"ex_date":"YYYY-MM-DD","pay_date":"YYYY-MM-DD","amount":0.0,"ccy":"USD","note":""}}],"summary":"1 บรรทัดบอกความถี่/นิสัยการจ่าย"}}
กติกา: ถ้าไม่รู้ข้อมูลจริงให้ตอบ {{"dividends":[],"summary":"ไม่พบข้อมูลที่ยืนยันได้"}} ห้ามแต่งตัวเลขเดา; วันที่ต้องเป็น YYYY-MM-DD; amount เป็นตัวเลขต่อหน่วย (ไม่ใช่เปอร์เซ็นต์); ex_date ต้องไม่เกินปี {year}"#,
        name = name, symbol = symbol, market = market, year = year
    );
    let msgs = json!([{ "role": "user", "content": prompt }]);
    let out = crate::broker::call_chat_messages(&st, &base, &key, &model, msgs, 0.15, 1500).await;
    if let Some(err) = out.get("error").and_then(|x| x.as_str()) {
        return (json!({"ok": false, "error": err}), vec![]);
    }
    let text = out.get("text").and_then(|x| x.as_str()).unwrap_or("");
    // ตัดทุกอย่างก่อน { แรก และหลัง } สุดท้าย (กัน fence/คำบรรยาย)
    let b0 = text.find('{');
    let e0 = text.rfind('}');
    let cleaned: String = match (b0, e0) {
        (Some(a), Some(b)) if a <= b => text[a..=b].to_string(),
        _ => String::new(),
    };
    let parsed: Value = match serde_json::from_str(&cleaned) {
        Ok(v) => v,
        Err(e) => return (json!({"ok": false, "error": format!("AI ตอบกลับไม่ใช่ JSON: {}", e), "raw": text.chars().take(400).collect::<String>()}), vec![]),
    };
    let divs = parsed.get("dividends").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let mut norm: Vec<Value> = Vec::new();
    for d in divs {
        let ex_str = d.get("ex_date").and_then(|x| x.as_str()).unwrap_or("");
        let pay_str = d.get("pay_date").and_then(|x| x.as_str()).unwrap_or("");
        let ex_ts = parse_d(ex_str);
        let pay_ts = parse_d(pay_str);
        let amount = d.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
        if amount <= 0.0 || ex_ts == 0 { continue; }
        let ccy = d.get("ccy").and_then(|x| x.as_str()).unwrap_or("USD").to_string();
        let note = d.get("note").and_then(|x| x.as_str()).map(|s| s.to_string());
        norm.push(json!({"ex_date": ex_ts, "pay_date": pay_ts, "amount": amount, "ccy": ccy, "note": note}));
    }
    let summary = parsed.get("summary").and_then(|x| x.as_str()).unwrap_or("").to_string();
    (json!({"ok": true, "summary": summary, "count": norm.len()}), norm)
}

fn parse_d(s: &str) -> i64 {
    s.trim().parse::<chrono::NaiveDate>()
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc().timestamp())
        .unwrap_or(0)
}