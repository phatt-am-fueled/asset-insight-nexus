use serde_json::json;

pub fn round_money(v: f64) -> f64 { (v * 100.0).round() / 100.0 }

/// จากงวดปันผลเก่า → เดา ex-date ถัดไป (quarterly/monthly cadence จาก gap ล่าสุด)
pub fn gap_cadence(last_ex: i64, prev_ex: Option<i64>) -> (i64, &'static str) {
    let days = prev_ex.map(|p| (last_ex - p) as f64 / 86400.0).unwrap_or(0.0);
    if days >= 300.0 { (365, "yearly") }
    else if days >= 150.0 { (182, "semi-annual") }
    else if days >= 60.0 { (91, "quarterly") }
    else if days >= 20.0 { (30, "monthly") }
    else { (90, "irregular") }
}

pub fn fmt_th(v: f64) -> String {
    if v.abs() >= 1e9 { format!("{:.1}B", v / 1e9) }
    else if v.abs() >= 1e6 { format!("{:.1}M", v / 1e6) }
    else if v.abs() >= 1e3 { format!("{:.1}K", v / 1e3) }
    else { format!("{:.2}", v) }
}

pub fn _unused() -> serde_json::Value { json!({}) }
