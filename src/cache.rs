use rusqlite::{params, Connection, Result};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
}

/// SQLite cache — ไฟล์ data/ain.db (mount volume)
pub struct Store {
    pub conn: Mutex<Connection>,
}

impl Store {
    pub fn open(file: &str) -> Result<Self> {
        let conn = Connection::open(file)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS kv (
               k TEXT PRIMARY KEY,
               v TEXT NOT NULL,
               ts INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS meta (
               k TEXT PRIMARY KEY,
               form TEXT NOT NULL,
               disp_t TEXT NOT NULL,
               disp_e TEXT NOT NULL,
               ccy TEXT,
               src TEXT,
               ts INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS analytics (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               symbol TEXT NOT NULL,
               market TEXT NOT NULL,
               kind TEXT NOT NULL DEFAULT 'summary',
               payload TEXT NOT NULL,
               ts INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS dividends (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               symbol TEXT NOT NULL,
               market TEXT NOT NULL,
               ex_date INTEGER,
               pay_date INTEGER,
               amount REAL NOT NULL DEFAULT 0,
               ccy TEXT NOT NULL DEFAULT 'THB',
               source TEXT NOT NULL DEFAULT 'manual',
               note TEXT,
               ts INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_div_sym ON dividends(symbol, market, ex_date);
             CREATE INDEX IF NOT EXISTS idx_analytics_sym ON analytics(symbol, market, kind, ts DESC);
             CREATE TABLE IF NOT EXISTS ledger (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               ts INTEGER NOT NULL,
               kind TEXT NOT NULL,
               symbol TEXT,
               market TEXT,
               ccy TEXT NOT NULL DEFAULT 'THB',
               amount REAL NOT NULL DEFAULT 0,
               amount_thb REAL NOT NULL DEFAULT 0,
               wallet_id TEXT,
               ref TEXT,
               note TEXT,
               meta TEXT
             );
             CREATE INDEX IF NOT EXISTS idx_ledger_ts ON ledger(ts DESC);
             CREATE INDEX IF NOT EXISTS idx_ledger_ref ON ledger(ref);",
        )?;
        let _ = conn.execute("ALTER TABLE analytics ADD COLUMN user_id INTEGER", []);
        let _ = conn.execute("ALTER TABLE ledger ADD COLUMN user_id INTEGER", []);
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS users (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               username TEXT NOT NULL UNIQUE COLLATE NOCASE,
               pass_hash TEXT NOT NULL,
               salt TEXT NOT NULL,
               created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS sessions (
               token TEXT PRIMARY KEY,
               user_id INTEGER NOT NULL,
               created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS portfolio_history (
               user_id INTEGER NOT NULL,
               day TEXT NOT NULL,
               ts INTEGER NOT NULL,
               value REAL NOT NULL DEFAULT 0,
               cost REAL NOT NULL DEFAULT 0,
               cash REAL NOT NULL DEFAULT 0,
               realized REAL NOT NULL DEFAULT 0,
               PRIMARY KEY (user_id, day)
             );",
        )?;
        Ok(Self { conn: Mutex::new(conn) })
    }
    fn uo(uid: i64) -> Option<i64> { if uid > 0 { Some(uid) } else { None } }
    fn pkey(uid: i64) -> String { if uid > 0 { format!("portfolio|u{}", uid) } else { "portfolio".to_string() } }

    // ---------- auth: users & sessions ----------
    pub fn count_users(&self) -> i64 {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return 0 };
        conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get::<_, i64>(0)).unwrap_or(0)
    }
    pub fn create_user(&self, username: &str, pass_hash: &str, salt: &str) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO users(username, pass_hash, salt, created_at) VALUES(?1,?2,?3,?4)",
            params![username, pass_hash, salt, now()],
        )?;
        Ok(conn.last_insert_rowid())
    }
    pub fn find_user(&self, username: &str) -> Option<(i64, String, String)> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT id, pass_hash, salt FROM users WHERE username = ?1 COLLATE NOCASE",
            params![username],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).ok()
    }
    pub fn get_user(&self, id: i64) -> Option<(i64, String)> {
        let conn = self.conn.lock().ok()?;
        conn.query_row("SELECT id, username FROM users WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    }
    pub fn list_users(&self) -> Vec<serde_json::Value> {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return vec![] };
        let mut out = Vec::new();
        if let Ok(mut st) = conn.prepare("SELECT id, username, created_at FROM users ORDER BY id ASC") {
            if let Ok(iter) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))) {
                for (id, username, created_at) in iter.flatten() {
                    out.push(serde_json::json!({ "id": id, "username": username, "created_at": created_at }));
                }
            }
        }
        out
    }
    pub fn create_session(&self, user_id: i64, token: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("INSERT OR REPLACE INTO sessions(token, user_id, created_at) VALUES(?1,?2,?3)", params![token, user_id, now()])?;
        Ok(())
    }
    pub fn session_user(&self, token: &str) -> Option<i64> {
        let conn = self.conn.lock().ok()?;
        conn.query_row("SELECT user_id FROM sessions WHERE token=?1", params![token], |r| r.get(0)).ok()
    }
    pub fn delete_session(&self, token: &str) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM sessions WHERE token=?1", params![token]);
        }
    }
    /// first account adopts legacy single-user data
    pub fn adopt_legacy(&self, uid: i64) {
        if let Ok(conn) = self.conn.lock() {
            if let Ok(pv) = conn.query_row("SELECT v FROM kv WHERE k='portfolio'", [], |r| r.get::<_, String>(0)) {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO kv(k, v, ts) VALUES(?1, ?2, ?3)",
                    params![Self::pkey(uid), pv, now()],
                );
            }
            let _ = conn.execute("UPDATE ledger SET user_id=?1 WHERE user_id IS NULL", params![uid]);
            let _ = conn.execute("UPDATE analytics SET user_id=?1 WHERE user_id IS NULL", params![uid]);
        }
    }

    // ---------- portfolio history snapshots ----------
    pub fn upsert_history(&self, uid: i64, day: &str, value: f64, cost: f64, cash: f64, realized: f64) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO portfolio_history(user_id, day, ts, value, cost, cash, realized) VALUES(?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(user_id, day) DO UPDATE SET ts=?3, value=?4, cost=?5, cash=?6, realized=?7",
                params![uid, day, now(), value, cost, cash, realized],
            );
        }
    }
    pub fn list_history(&self, uid: i64, limit: i64) -> Vec<serde_json::Value> {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return vec![] };
        let mut out = Vec::new();
        if let Ok(mut st) = conn.prepare("SELECT day, ts, value, cost, cash, realized FROM portfolio_history WHERE user_id=?1 ORDER BY day DESC LIMIT ?2") {
            if let Ok(iter) = st.query_map(params![uid, limit], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, f64>(2)?, r.get::<_, f64>(3)?, r.get::<_, f64>(4)?, r.get::<_, f64>(5)?))) {
                for (day, ts, value, cost, cash, realized) in iter.flatten() {
                    out.push(serde_json::json!({ "day": day, "ts": ts, "value": value, "cost": cost, "cash": cash, "realized": realized }));
                }
            }
        }
        out.reverse();
        out
    }

    pub fn get_json(&self, key: &str, ttl: i64) -> Option<serde_json::Value> {
        let conn = self.conn.lock().ok()?;
        let (v, ts): (String, i64) = conn
            .query_row("SELECT v, ts FROM kv WHERE k=?1", params![key], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .ok()?;
        if now() - ts > ttl { return None; }
        serde_json::from_str(&v).ok()
    }

    pub fn set_json(&self, key: &str, v: &serde_json::Value) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO kv(k,v,ts) VALUES(?1,?2,?3)
                 ON CONFLICT(k) DO UPDATE SET v=?2, ts=?3",
                params![key, v.to_string(), now()],
            );
        }
    }

    /// แคชชื่อ asset (disp_t = ชื่อไทย, disp_e = ชื่ออังกฤษ) ttl วินาที
    pub fn get_name(&self, mkt: &str, sym: &str, ttl: i64) -> Option<(String, String, String, Option<String>)> {
        let key = format!("name|{}|{}", mkt.to_uppercase(), sym.to_uppercase());
        let conn = self.conn.lock().ok()?;
        let row = conn
            .query_row(
                "SELECT form, disp_t, disp_e, ccy, src, ts FROM meta WHERE k=?1",
                params![key],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)?,
                    ))
                },
            )
            .ok()?;
        let (form, disp_t, disp_e, ccy, _src, ts) = row;
        if now() - ts > ttl { return None; }
        Some((form, disp_t, disp_e, ccy))
    }

    pub fn set_name(
        &self,
        mkt: &str,
        sym: &str,
        disp_t: &str,
        disp_e: &str,
        ccy: Option<&str>,
        src: &str,
    ) {
        let key = format!("name|{}|{}", mkt.to_uppercase(), sym.to_uppercase());
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO meta(k,form,disp_t,disp_e,ccy,src,ts) VALUES(?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(k) DO UPDATE SET form=?2, disp_t=?3, disp_e=?4, ccy=?5, src=?6, ts=?7",
                params![key, sym, disp_t, disp_e, ccy, src, now()],
            );
        }
    }

    // ---------- portfolio (assets/watchlist) ----------
    pub fn get_portfolio(&self, uid: i64) -> Option<serde_json::Value> {
        let conn = self.conn.lock().ok()?;
        let key = Self::pkey(uid);
        let (v, _ts): (String, i64) = conn
            .query_row("SELECT v, ts FROM kv WHERE k=?1", params![key], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .ok()?;
        serde_json::from_str(&v).ok()
    }

    pub fn set_portfolio(&self, uid: i64, v: &serde_json::Value) {
        if let Ok(conn) = self.conn.lock() {
            let key = Self::pkey(uid);
            let _ = conn.execute(
                "INSERT INTO kv(k,v,ts) VALUES(?1,?2,?3)
                 ON CONFLICT(k) DO UPDATE SET v=?2, ts=?3",
                params![key, v.to_string(), now()],
            );
        }
    }

    // ---------- AI analysis history ----------
    pub fn push_analysis(&self, uid: i64, symbol: &str, market: &str, kind: &str, payload: &serde_json::Value) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO analytics(symbol, market, kind, payload, ts, user_id) VALUES(?1,?2,?3,?4,?5,?6)",
            params![symbol.to_uppercase(), market.to_uppercase(), kind, payload.to_string(), now(), Self::uo(uid)],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn delete_analysis(&self, uid: i64, id: i64) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.execute("DELETE FROM analytics WHERE id=?1 AND user_id IS ?2", params![id, Self::uo(uid)])?)
    }

    pub fn list_analysis(&self, uid: i64, symbol: &str, market: &str, kind: Option<&str>, limit: i64) -> Vec<serde_json::Value> {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return vec![] };
        let sql = match kind {
            Some(_) => "SELECT id, kind, payload, ts FROM analytics WHERE symbol=?1 AND market=?2 AND kind=?3 AND user_id IS ?4 ORDER BY ts DESC LIMIT ?5",
            None => "SELECT id, kind, payload, ts FROM analytics WHERE symbol=?1 AND market=?2 AND user_id IS ?3 ORDER BY ts DESC LIMIT ?4",
        };
        let mut out = Vec::new();
        let read = |id: i64, k: String, p: String, t: i64| -> Option<serde_json::Value> {
            let payload = serde_json::from_str::<serde_json::Value>(&p).ok()?;
            Some(serde_json::json!({ "id": id, "kind": k, "payload": payload, "ts": t }))
        };
        let res = match kind {
            Some(k) => conn.prepare(sql).ok().and_then(|mut stmt| {
                let iter = stmt.query_map(params![symbol.to_uppercase(), market.to_uppercase(), k, Self::uo(uid), limit], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                }).ok()?;
                for row in iter.flatten() {
                    let (id, kk, pp, tt): (i64, String, String, i64) = row;
                    if let Some(v) = read(id, kk, pp, tt) { out.push(v); }
                }
                Some(())
            }),
            None => conn.prepare(sql).ok().and_then(|mut stmt| {
                let iter = stmt.query_map(params![symbol.to_uppercase(), market.to_uppercase(), Self::uo(uid), limit], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                }).ok()?;
                for row in iter.flatten() {
                    let (id, kk, pp, tt): (i64, String, String, i64) = row;
                    if let Some(v) = read(id, kk, pp, tt) { out.push(v); }
                }
                Some(())
            }),
        };
        let _ = res;
        out
    }

    pub fn latest_summaries(&self, uid: i64, limit: i64) -> Vec<serde_json::Value> {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return vec![] };
        let sql = "SELECT symbol, market, payload, ts FROM analytics a WHERE a.kind='summary' AND a.user_id IS ?2 AND ts = (SELECT MAX(ts) FROM analytics b WHERE b.symbol=a.symbol AND b.market=a.market AND b.kind='summary' AND b.user_id IS ?2) ORDER BY ts DESC LIMIT ?1";
        let mut stmt = match conn.prepare(sql) { Ok(s) => s, Err(_) => return vec![] };
        let iter = stmt.query_map(params![limit, Self::uo(uid)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        });
        match iter {
            Ok(it) => it
                .filter_map(|row| row.ok())
                .filter_map(|(symbol, market, payload_s, ts)| {
                    let payload = serde_json::from_str::<serde_json::Value>(&payload_s).ok()?;
                    Some(serde_json::json!({ "symbol": symbol, "market": market, "payload": payload, "ts": ts }))
                })
                .collect(),
            Err(_) => vec![],
        }
    }

    pub fn list_all_analysis(&self, uid: i64) -> Vec<serde_json::Value> {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return vec![] };
        let mut out = Vec::new();
        if let Ok(mut st) = conn.prepare("SELECT id, symbol, market, kind, payload, ts FROM analytics WHERE user_id IS ?1 ORDER BY ts DESC") {
            if let Ok(iter) = st.query_map(params![Self::uo(uid)], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?))) {
                for (id, symbol, market, kind, payload_s, ts) in iter.flatten() {
                    let payload = serde_json::from_str::<serde_json::Value>(&payload_s).unwrap_or(serde_json::json!({}));
                    out.push(serde_json::json!({ "id": id, "symbol": symbol, "market": market, "kind": kind, "payload": payload, "ts": ts }));
                }
            }
        }
        out
    }

    // ---------- stats & dump ----------
    fn scalar_u64(&self, sql: &str) -> u64 {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return 0 };
        conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0) as u64
    }

    /// นำเข้าข้อมูลจาก dump (ใช้ย้าย/กู้คืนฐานข้อมูล) — เขียนทับแถวตาม id
    pub fn import_dump(&self, v: &serde_json::Value) -> Result<(usize, usize, usize)> {
        let conn = self.conn.lock().map_err(|_| rusqlite::Error::InvalidQuery)?;
        let mut na = 0usize; let mut nd = 0usize; let mut nl = 0usize;
        if let Some(p) = v.get("portfolio") {
            if !p.is_null() {
                let _ = conn.execute("INSERT OR REPLACE INTO kv (k, v, ts) VALUES ('portfolio', ?1, ?2)", params![p.to_string(), now()]);
            }
        }
        if let Some(arr) = v.get("kv").and_then(|x| x.as_array()) {
            for it in arr {
                let k = it.get("k").and_then(|x| x.as_str()).unwrap_or("");
                if k.is_empty() || k == "portfolio" { continue; }
                let vv = it.get("v").map(|x| x.to_string()).unwrap_or_else(|| "null".to_string());
                let ts = it.get("ts").and_then(|x| x.as_i64()).unwrap_or_else(now);
                let _ = conn.execute("INSERT OR REPLACE INTO kv (k, v, ts) VALUES (?1, ?2, ?3)", params![k, vv, ts]);
            }
        }
        if let Some(arr) = v.get("analytics").and_then(|x| x.as_array()) {
            for it in arr {
                let id = it.get("id").and_then(|x| x.as_i64()).unwrap_or(0);
                let symbol = it.get("symbol").and_then(|x| x.as_str()).unwrap_or("");
                if symbol.is_empty() { continue; }
                let market = it.get("market").and_then(|x| x.as_str()).unwrap_or("US");
                let kind = it.get("kind").and_then(|x| x.as_str()).unwrap_or("summary");
                let payload = it.get("payload").map(|x| x.to_string()).unwrap_or_else(|| "{}".to_string());
                let ts = it.get("ts").and_then(|x| x.as_i64()).unwrap_or_else(now);
                let r = if id > 0 {
                    conn.execute("INSERT OR REPLACE INTO analytics (id, symbol, market, kind, payload, ts) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![id, symbol, market, kind, payload, ts])
                } else {
                    conn.execute("INSERT INTO analytics (symbol, market, kind, payload, ts) VALUES (?1, ?2, ?3, ?4, ?5)", params![symbol, market, kind, payload, ts])
                };
                if r.is_ok() { na += 1; }
            }
        }
        if let Some(arr) = v.get("dividends").and_then(|x| x.as_array()) {
            for it in arr {
                let id = it.get("id").and_then(|x| x.as_i64()).unwrap_or(0);
                let symbol = it.get("symbol").and_then(|x| x.as_str()).unwrap_or("");
                if symbol.is_empty() { continue; }
                let market = it.get("market").and_then(|x| x.as_str()).unwrap_or("US");
                let ex = it.get("ex_date").and_then(|x| x.as_i64());
                let pay = it.get("pay_date").and_then(|x| x.as_i64());
                let amount = it.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
                let ccy = it.get("ccy").and_then(|x| x.as_str()).unwrap_or("THB");
                let source = it.get("source").and_then(|x| x.as_str()).unwrap_or("manual");
                let note = it.get("note").and_then(|x| x.as_str());
                let ts = it.get("ts").and_then(|x| x.as_i64()).unwrap_or_else(now);
                let r = if id > 0 {
                    conn.execute("INSERT OR REPLACE INTO dividends (id, symbol, market, ex_date, pay_date, amount, ccy, source, note, ts) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)", params![id, symbol, market, ex, pay, amount, ccy, source, note, ts])
                } else {
                    conn.execute("INSERT INTO dividends (symbol, market, ex_date, pay_date, amount, ccy, source, note, ts) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", params![symbol, market, ex, pay, amount, ccy, source, note, ts])
                };
                if r.is_ok() { nd += 1; }
            }
        }
        if let Some(arr) = v.get("ledger").and_then(|x| x.as_array()) {
            for it in arr {
                let id = it.get("id").and_then(|x| x.as_i64()).unwrap_or(0);
                let kind = it.get("kind").and_then(|x| x.as_str()).unwrap_or("dividend");
                let symbol = it.get("symbol").and_then(|x| x.as_str());
                let market = it.get("market").and_then(|x| x.as_str());
                let ccy = it.get("ccy").and_then(|x| x.as_str()).unwrap_or("THB");
                let amount = it.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
                let amount_thb = it.get("amount_thb").and_then(|x| x.as_f64()).unwrap_or(amount);
                let wallet_id = it.get("wallet_id").and_then(|x| x.as_str());
                let refk = it.get("ref").and_then(|x| x.as_str());
                let note = it.get("note").and_then(|x| x.as_str());
                let meta = it.get("meta").map(|x| x.to_string());
                let ts = it.get("ts").and_then(|x| x.as_i64()).unwrap_or_else(now);
                let r = if id > 0 {
                    conn.execute("INSERT OR REPLACE INTO ledger (id, ts, kind, symbol, market, ccy, amount, amount_thb, wallet_id, ref, note, meta) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)", params![id, ts, kind, symbol, market, ccy, amount, amount_thb, wallet_id, refk, note, meta])
                } else {
                    conn.execute("INSERT INTO ledger (ts, kind, symbol, market, ccy, amount, amount_thb, wallet_id, ref, note, meta) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)", params![ts, kind, symbol, market, ccy, amount, amount_thb, wallet_id, refk, note, meta])
                };
                if r.is_ok() { nl += 1; }
            }
        }
        Ok((na, nd, nl))
    }

    /// สำรองฐานข้อมูลแบบ consistent ผ่าน SQLite (VACUUM INTO) — ใช้ย้าย/สำรองข้อมูล
    pub fn vacuum_into(&self, dest: &str) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| rusqlite::Error::InvalidQuery)?;
        let _ = std::fs::remove_file(dest);
        let esc = dest.replace('\'', "''");
        conn.execute_batch(&format!("VACUUM INTO '{}';", esc))?;
        Ok(())
    }

    pub fn stats(&self) -> serde_json::Value {
        let path = db_path();
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let port = self.get_portfolio(0).unwrap_or(serde_json::json!({}));
        let assets_n = port.get("assets").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
        let watch_n = port.get("watchlist").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
        let saved_at = {
            let conn = self.conn.lock().ok();
            conn.and_then(|c| c.query_row("SELECT ts FROM kv WHERE k='portfolio'", [], |r| r.get::<_, i64>(0)).ok())
        };
        serde_json::json!({
            "ok": true,
            "path": path.to_string_lossy(),
            "size_bytes": size,
            "kv_rows": self.scalar_u64("SELECT count(*) FROM kv"),
            "meta_rows": self.scalar_u64("SELECT count(*) FROM meta"),
            "analytics_rows": self.scalar_u64("SELECT count(*) FROM analytics"),
            "dividends_rows": self.scalar_u64("SELECT count(*) FROM dividends"),
            "ledger_rows": self.scalar_u64("SELECT count(*) FROM ledger"),
            "portfolio_assets": assets_n,
            "portfolio_watch": watch_n,
            "portfolio_saved_at": saved_at,
            "version": env!("CARGO_PKG_VERSION"),
        })
    }

    pub fn dump(&self) -> serde_json::Value {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return serde_json::json!({"error":"db"}) };
        let kv: Vec<serde_json::Value> = conn
            .prepare("SELECT k, v, ts FROM kv ORDER BY k")
            .ok()
            .and_then(|mut st| st.query_map([], |r| {
                let k: String = r.get(0)?; let v: String = r.get(1)?; let t: i64 = r.get(2)?;
                Ok(serde_json::json!({"k": k, "v": serde_json::from_str::<serde_json::Value>(&v).unwrap_or(serde_json::json!(v)), "ts": t}))
            }).ok().map(|it| it.flatten().collect()))
            .unwrap_or_default();
        let analytics: Vec<serde_json::Value> = conn
            .prepare("SELECT id, symbol, market, kind, payload, ts FROM analytics ORDER BY id")
            .ok()
            .and_then(|mut st| st.query_map([], |r| {
                let id: i64 = r.get(0)?; let symbol: String = r.get(1)?; let market: String = r.get(2)?;
                let kind: String = r.get(3)?; let payload: String = r.get(4)?; let ts: i64 = r.get(5)?;
                Ok(serde_json::json!({"id": id, "symbol": symbol, "market": market, "kind": kind, "payload": serde_json::from_str::<serde_json::Value>(&payload).unwrap_or(serde_json::json!(payload)), "ts": ts}))
            }).ok().map(|it| it.flatten().collect()))
            .unwrap_or_default();
        let portfolio: Option<serde_json::Value> = conn
            .query_row("SELECT v FROM kv WHERE k='portfolio'", [], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let dividends: Vec<serde_json::Value> = conn
            .prepare("SELECT id, symbol, market, ex_date, pay_date, amount, ccy, source, note, ts FROM dividends ORDER BY id")
            .ok()
            .and_then(|mut st| st.query_map([], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, i64>(0)?, "symbol": r.get::<_, String>(1)?, "market": r.get::<_, String>(2)?,
                    "ex_date": r.get::<_, Option<i64>>(3)?, "pay_date": r.get::<_, Option<i64>>(4)?,
                    "amount": r.get::<_, f64>(5)?, "ccy": r.get::<_, String>(6)?, "source": r.get::<_, String>(7)?,
                    "note": r.get::<_, Option<String>>(8)?, "ts": r.get::<_, i64>(9)?,
                }))
            }).ok().map(|it| it.flatten().collect()))
            .unwrap_or_default();
        let ledger_v: Vec<serde_json::Value> = conn
            .prepare("SELECT id, ts, kind, symbol, market, ccy, amount, amount_thb, wallet_id, ref, note, meta FROM ledger ORDER BY id")
            .ok()
            .and_then(|mut st| st.query_map([], |r| {
                let meta_s: Option<String> = r.get(11)?;
                Ok(serde_json::json!({
                    "id": r.get::<_, i64>(0)?, "ts": r.get::<_, i64>(1)?, "kind": r.get::<_, String>(2)?,
                    "symbol": r.get::<_, Option<String>>(3)?, "market": r.get::<_, Option<String>>(4)?,
                    "ccy": r.get::<_, String>(5)?, "amount": r.get::<_, f64>(6)?, "amount_thb": r.get::<_, f64>(7)?,
                    "wallet_id": r.get::<_, Option<String>>(8)?, "ref": r.get::<_, Option<String>>(9)?,
                    "note": r.get::<_, Option<String>>(10)?,
                    "meta": meta_s.and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()),
                }))
            }).ok().map(|it| it.flatten().collect()))
            .unwrap_or_default();
        serde_json::json!({
            "app": "asset-insight-nexus",
            "version": env!("CARGO_PKG_VERSION"),
            "exported_at": chrono::Utc::now().to_rfc3339(),
            "portfolio": portfolio,
            "analytics": analytics,
            "dividends": dividends,
            "ledger": ledger_v,
            "kv": kv,
        })
    }
    // ---------- cash ledger (dividends / auto-redemption / buys) ----------
    pub fn push_ledger(&self, uid: i64, kind: &str, symbol: Option<&str>, market: Option<&str>, ccy: &str, amount: f64, amount_thb: f64, wallet_id: Option<&str>, ref_key: Option<&str>, note: Option<&str>, meta: Option<&serde_json::Value>) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let meta_s = meta.map(|m| m.to_string());
        conn.execute(
            "INSERT INTO ledger(ts, kind, symbol, market, ccy, amount, amount_thb, wallet_id, ref, note, meta, user_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![now(), kind, symbol.map(|s| s.to_uppercase()), market.map(|s| s.to_uppercase()), ccy, amount, amount_thb, wallet_id, ref_key, note, meta_s, Self::uo(uid)],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_ledger(&self, uid: i64, limit: i64) -> Vec<serde_json::Value> {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return vec![] };
        let mut out = Vec::new();
        if let Ok(mut st) = conn.prepare("SELECT id, ts, kind, symbol, market, ccy, amount, amount_thb, wallet_id, ref, note, meta FROM ledger WHERE user_id IS ?1 ORDER BY ts DESC, id DESC LIMIT ?2") {
            if let Ok(iter) = st.query_map(params![Self::uo(uid), limit], |r| {
                Ok((
                    r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, String>(5)?,
                    r.get::<_, f64>(6)?, r.get::<_, f64>(7)?, r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<String>>(9)?, r.get::<_, Option<String>>(10)?, r.get::<_, Option<String>>(11)?,
                ))
            }) {
                for row in iter.flatten() {
                    let (id, ts, kind, symbol, market, ccy, amount, amount_thb, wallet_id, ref_s, note, meta_s) = row;
                    let meta = meta_s.and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
                    out.push(serde_json::json!({
                        "id": id, "ts": ts, "kind": kind, "symbol": symbol, "market": market,
                        "ccy": ccy, "amount": amount, "amount_thb": amount_thb, "wallet_id": wallet_id,
                        "ref": ref_s, "note": note, "meta": meta,
                    }));
                }
            }
        }
        out
    }

    pub fn delete_ledger(&self, uid: i64, id: i64) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.execute("DELETE FROM ledger WHERE id=?1 AND user_id IS ?2", params![id, Self::uo(uid)])?)
    }

    // ---------- dividends ----------
    pub fn push_div(&self, symbol: &str, market: &str, ex_date: Option<i64>, pay_date: Option<i64>, amount: f64, ccy: &str, source: &str, note: Option<&str>) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO dividends(symbol, market, ex_date, pay_date, amount, ccy, source, note, ts) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![symbol.to_uppercase(), market.to_uppercase(), ex_date, pay_date, amount, ccy, source, note, now()],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_divs(&self, symbol: &str, market: &str) -> Vec<serde_json::Value> {
        let conn = match self.conn.lock() { Ok(c) => c, Err(_) => return vec![] };
        let all = symbol.is_empty() && market.is_empty();
        #[derive(Clone)]
        struct Row(i64, String, String, Option<i64>, Option<i64>, f64, String, String, Option<String>);
        let mut rows: Vec<Row> = Vec::new();
        if all {
            if let Ok(mut st) = conn.prepare("SELECT id, symbol, market, ex_date, pay_date, amount, ccy, source, note FROM dividends ORDER BY COALESCE(ex_date, pay_date, ts) ASC") {
                if let Ok(iter) = st.query_map([], |r| Ok(Row(r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))) {
                    rows = iter.flatten().collect();
                }
            }
        } else if let Ok(mut st) = conn.prepare("SELECT id, symbol, market, ex_date, pay_date, amount, ccy, source, note FROM dividends WHERE symbol=?1 AND market=?2 ORDER BY COALESCE(ex_date, pay_date, ts) ASC") {
            if let Ok(iter) = st.query_map(params![symbol.to_uppercase(), market.to_uppercase()], |r| Ok(Row(r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))) {
                rows = iter.flatten().collect();
            }
        }
        rows.into_iter().map(|Row(id, symbol, market, ex, pay, amount, ccy, source, note)| {
            serde_json::json!({"id": id, "symbol": symbol, "market": market, "ex_date": ex, "pay_date": pay, "amount": amount, "ccy": ccy, "source": source, "note": note})
        }).collect()
    }

    pub fn update_div(&self, id: i64, ex_date: Option<i64>, pay_date: Option<i64>, amount: f64, ccy: &str, note: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE dividends SET ex_date=?1, pay_date=?2, amount=?3, ccy=?4, note=?5 WHERE id=?6",
            params![ex_date, pay_date, amount, ccy, note, id],
        )?;
        Ok(())
    }

    pub fn delete_div(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM dividends WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn clear_yahoo_divs(&self, symbol: &str, market: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM dividends WHERE symbol=?1 AND market=?2 AND source='yahoo'", params![symbol.to_uppercase(), market.to_uppercase()])?;
        Ok(())
    }

}


pub fn db_path() -> PathBuf {
    std::env::var("AINS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("data/ain.db"))
}
