use serde_json::Value;

#[allow(dead_code)]
pub const CUR_MAP: &[(&str, &str, &str)] = &[
    //  (currency code, Thai label, symbol)
    ("USD", "ดอลลาร์สหรัฐ", "$"),
    ("THB", "บาท", "฿"),
    ("JPY", "เยน", "¥"),
    ("CNY", "หยวน", "¥"),
    ("HKD", "ดอลลาร์ฮ่องกง", "HK$"),
];

/// FX matrix เดิม — ถ้าไม่มี database ใช้ชุดนี้เป็นค่าเริ่มต้น
pub fn default_matrix() -> Value {
    serde_json::json!({
        "base": "THB",
        "THB": { "name": "บาท", "divisor": 1 },
        "USD": { "name": "ดอลลาร์สหรัฐ", "rate": 33.60 },
        "JPY": { "name": "เยน", "rate": 0.214 },
        "CNY": { "name": "หยวน", "rate": 4.60 },
        "HKD": { "name": "ดอลลาร์ฮ่องกง", "rate": 4.31 },
    })
}

/// หา rate/name ของ ccy จาก DB + fallback เมทริกซ์
#[allow(dead_code)]
pub fn resolve_ccy(_ccy: &str) -> (f64, String) {
    // อนาคต: SELECT rate FROM fx_rates WHERE ccy=? + TTL — ตอนนี้ static
    match _ccy.to_uppercase().as_str() {
        "USD" => (33.60, "ดอลลาร์สหรัฐ".into()),
        "THB" => (1.0, "บาท".into()),
        "JPY" => (0.214, "เยน".into()),
        "CNY" => (4.60, "หยวน".into()),
        "HKD" => (4.31, "ดอลลาร์ฮ่องกง".into()),
        "GOLD" => (0.0, "ทองคำ".into()),
        other => (1.0, other.to_string()),
    }
}

/// Convert amount จากสกุล ccy เป็น THB
#[allow(dead_code)]
pub fn to_thb(amount: f64, ccy: &str) -> f64 {
    let (rate, _) = resolve_ccy(ccy);
    if rate == 0.0 { amount } else { amount * rate }
}
