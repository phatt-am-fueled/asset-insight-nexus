# Asset Insight Nexus ✦ (Rust + Docker)

พอร์ตการลงทุนส่วนตัว — **backend Rust (axum) ใน Docker** + frontend Single-file HTML/JS
ราคาหุ้นไทย/สหรัฐ/ญี่ปุ่น/จีน, คริปโต, ทองคำ · ข่าว + AI วิเคราะห์ · ชื่อ asset อัตโนมัติจากศูนย์กลาง

## เปิดใช้ (Docker)

```sh
docker build -t asset-insight-rs:local .
docker run -d --name asset-insight-nexus \
  -p 6790:6767 \
  -v "$PWD/data:/app/data" \
  asset-insight-rs:local
# เปิด http://localhost:6790
```

เปลี่ยน port: แก้เลขหน้า `6790` (port ใน container จะเป็น 6767 เสมอ)
หรือใช้ compose: `AINS_PORT=xxxx docker compose up -d` (Docker Compose v2)

## เปิดใช้ (รันตรง ไม่มี Docker)

```sh
cargo run --release          # http://localhost:6767  (AINS_PORT=xxxx เพื่อเปลี่ยน)
```


- ราคาแคชตาม TTL (quote 60s, tf รายชั่วโมง 120s, รายวัน 900s) + คืน `cached` flag
- 429/cool-down เดิมถูก WAL SQLite แทน cache ไฟล์; retry อยู่ใน reqwest
- **asset name อัตโนมัติ**: source = Yahoo search (shortName) + คอลัมน์ disp_t/disp_e แคช 30 วัน (แก้/เพิ่มชื่อได้จากภายนอก)

## Env vars

```
AINS_PORT    port ใน container (default 6767)
AINS_BIND    bind addr (default 0.0.0.0:6767)
AINS_WEB     โฟลเดอร์ static (default web)
AINS_DATA    ไฟล์ sqlite (default data/ain.db)
AINS_AI_BASE / AINS_AI_KEY / AINS_AI_MODEL   AI provider (DeepSeek / OpenRouter / Ollama)
```

AI providers ที่รองรับ: DeepSeek, OpenRouter (base+key เดียวกัน), Ollama local —
**งานวิเคราะห์ทั้งหมดรันฝั่งเซิร์ฟเวอร์แบบ async** ไม่เปิดเผย key ให้ client

## ฟีเจอร์

- ตลาด: หุ้นไทย/สหรัฐ/ญี่ปุ่น/จีน-ฮ่องกง (Yahoo), คริปโต (Binance→CoinGecko), ทองคำ (GC=F + ราคาทองไทย)
- ธีม dark อนิเมะ w/ rotator 20+20 รูป, watchlist banner, การ์ด P&L, FX, sparkline 15 วัน, TF chart, ข่าว Horizon + AI วิเคราะห์
- **เพิ่มสินทรัพย์** → พิมพ์ symbol → ชื่อ/สกุลเงินมาจาก broker (localStorage cache + auto)
- หน้าเดียว: holdings + watchlist (คอลัมน์เดียวยาวทุกจอ) + หน้ารายละเอียด + settings
- export/import JSON, FX override, Ai key (client-side calls ถูกย้ายไป /api/ai/* แล้ว), แก้ราคา manual

## โครงสร้าง

```
web/            frontend สำเร็จรูป (index.html + art/)
src/            rust (axum)
data/           sqlite (own by container, คุณเป็นเจ้าของ volume)
legacy/         assist.py + python gen tools (อ่านอย่างเดียว, ไม่โดนรัน)
Dockerfile      build → run (multi-stage 11MB binary + slim base)
```

## หมายเหตุ

- Port 6767 บนเครื่องคุณถูก container อื่น (bff-ecdh-integrity) ใช้ → compose default 6790, แก้ `AINS_PORT` env ได้
- Docker บนเครื่องนี้เป็น v24 → ถ้า `docker compose` ไม่มี ให้ `docker run` ตาม เปิดใช้ (Docker)
