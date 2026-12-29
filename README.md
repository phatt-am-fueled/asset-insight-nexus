# Asset Insight Nexus ✦ v1.0.0

พอร์ตการลงทุนส่วนตัว — **backend Rust (axum) + SQLite ใน Docker** และ frontend single-file (`web/index.html`) ธีมอนิเมะโทนมืด (ภาษาไทย)

- ราคา/กราฟ: หุ้นไทย · สหรัฐ · ญี่ปุ่น · จีน/ฮ่องกง (Yahoo) · คริปโต (Binance → CoinGecko) · ทองคำ · กองทุนรวมไทย (FUND: NAV รายวัน, บริบทกองทุนแม่ JEPQ, Yield TTM, FX)
- ข่าว + AI วิเคราะห์ (แคชใน DB ไม่เกิน 1 เดือน — กดวิเคราะห์เองเท่านั้น), AI Chat + แท็บ "วิเคราะห์พอร์ต"
- เงินสด/กระเป๋า, เงินปันผล & Auto-redemption, ประวัติการเงิน (ledger), P&L รวม realized + unrealized
- ตั้งค่า AI provider (DeepSeek / OpenRouter / OpenCode / Ollama) เก็บใน localStorage ของเบราว์เซอร์

## เปิดใช้ (Docker — แนะนำ)

```sh
docker build -t asset-insight-rs:local .
docker run -d --name asset-insight-nexus \
  -p 6790:6767 \
  -v ain-data:/app/data \
  --restart unless-stopped \
  asset-insight-rs:local
# เปิด http://localhost:6790
```

- เปลี่ยน port: แก้เลขหน้า `6790` (ใน container เป็น 6767 เสมอ)
- **อย่าใช้ bind mount `./data:/app/data`** — Docker Desktop (macOS) ไม่ persist WAL ของ SQLite ให้ durable (ข้อมูลหายเมื่อ container restart) ให้ใช้ named volume `ain-data` ตามด้านบน
- หรือใช้ compose: `docker compose up -d --build` (อ่าน `AINS_PORT` และ `AINS_AI_*` จาก `.env` ได้ — ดู `.env.example`)

## เปิดใช้ (รันตรง ไม่มี Docker)

```sh
cargo run --release          # http://localhost:6767  (AINS_PORT=xxxx เพื่อเปลี่ยน)
cargo test --release
```

## Env vars

| ตัวแปร | ค่า default | หมายเหตุ |
|---|---|---|
| `AINS_PORT` / `AINS_BIND` | `6767` / `0.0.0.0:6767` | port/bind ภายใน container |
| `AINS_WEB` | `web` | โฟลเดอร์ static |
| `AINS_DATA` | `data/ain.db` | ไฟล์ SQLite |
| `AINS_AI_BASE` / `AINS_AI_KEY` / `AINS_AI_MODEL` | — | AI provider ฝั่งเซิร์ฟเวอร์ (ไม่บังคับ — ผู้ใช้ตั้งในหน้า ตั้งค่า ได้เช่นกัน) |

## ข้อมูล & สำรองข้อมูล

ข้อมูลอยู่ใน SQLite (`kv`, `meta`, `analytics`, `dividends`, `ledger`) บน named volume `ain-data`

- `GET /api/db/dump` — ดาวน์โหลด JSON ทั้งฐานข้อมูล
- `POST /api/db/import` — นำเข้า dump (ย้าย/กู้คืน)
- `POST /api/db/backup` — `VACUUM INTO` สำเนาไฟล์ใน volume

> อย่าเปิด SQLite จาก host ขณะ container รันอยู่ — ใช้ API ด้านบนเท่านั้น

## API หลัก

`/api/health`, `/api/portfolio`, `/api/quote`, `/api/search`, `/api/news`, `/api/analysis` (GET/POST/DELETE), `/api/divs` (+forecast/refresh/ai-find), `/api/ledger`, `/api/fundctx/:symbol`, `/api/ai/one`, `/api/db/*`

## โครงสร้าง

```
src/            Rust backend (axum) — broker, cache (SQLite), funds, news, server, fx, divai
web/index.html  frontend ทั้งหมด (HTML + CSS + JS)
web/art/        รูปภาพ pre-gen (rotator 20+20, banner, logo.svg)
Cargo.toml      Rust manifest
Dockerfile      multi-stage build → runtime → /app/web + /app/asset-insight-rs
docker-compose.yml
NOTES.md        บันทึกการพัฒนา (log รายรอบ)
.env.example    ตัวอย่าง env (คัดลอกเป็น .env แล้วแก้)
```

ไม่ถูก track ใน git: `data/`, `data-backup/`, `legacy/` (python เดิม), `target/`, `.env*` — ดู `.gitignore`

## Workflow (branch protected)

- `main` ถูก protect ไว้ — **ห้าม push ตรง** ต้องสร้าง branch แล้วเปิด Pull Request (MR) เสมอ
- แนะนำชื่อ branch: `feat/...`, `fix/...`, `chore/...` แล้ว merge ผ่าน PR
- เวอร์ชันปัจจุบัน: **v1.0.0** (tag `1.0.0`; health ที่ `/api/health` แสดง version)
