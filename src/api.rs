use serde_json::{json, Value};

#[allow(dead_code)]
pub fn err(msg: impl Into<String>) -> Value {
    json!({ "error": msg.into() })
}

/// ตัดคำแปลก ๆ แบบเดียวกับ guessMarket ฝั่ง frontend — ใช้รวมผล search
pub fn guess_market(sym: &str) -> &'static str {
    let s = sym.trim().to_uppercase();
    if s == "XAU" || s.contains("GC=F") { return "GOLD"; }
    if s.ends_with(".BK") { return "TH"; }
    if s.ends_with(".T") { return "JP"; }
    if s.ends_with(".SS") || s.ends_with(".SZ") || s.ends_with(".HK") || s.ends_with(".SH") { return "CN"; }
    if s.ends_with("USDT") || s.ends_with("USDC") || s.ends_with("BUSD") || s.ends_with("FDUSD") || s.ends_with("-USD") {
        return "CRYPTO";
    }
    if !s.is_empty()
        && s.len() >= 2
        && s.len() <= 5
        && s.chars().all(|c| c.is_ascii_alphabetic())
    {
        return "US";
    }
    "US"
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn market_guess() {
        assert_eq!(guess_market("PTT"), "US");
        assert_eq!(guess_market("PTT.BK"), "TH");
        assert_eq!(guess_market("7203.T"), "JP");
        assert_eq!(guess_market("0700.HK"), "CN");
        assert_eq!(guess_market("SOL"), "US");
        assert_eq!(guess_market("BTCUSDT"), "CRYPTO");
    }
}
