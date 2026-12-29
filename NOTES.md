## ย้ายเป็น Rust + Docker (2026-12-29, รอบ 23 — แทนที่ assist.py ตามที่ผู้ใช้เลือก "แทนที่โฟลเดอร์เดิม")
- โครงสร้างใหม่: src/ (Rust axum 7 ไฟล์), web/ (frontend index.html+art ย้ายจากราก), data/ (SQLite ain.db), legacy/ (assist.py + gen_* + NOTES เก่า + .cache), Dockerfile (multi-stage rust:1.88-slim → debian slim), docker-compose.yml (AINS_PORT env), .env.example, .dockerignore
- API เดิมถูกแทนด้วย Rust: /api/health, /api/quote (quote/hist1/hist3/hist12 + tf 1h/4h/1d/1w/1m/15d), /api/news (Google RSS), /api/search (Yahoo search), /api/dashboard, /api/ai/one, /api/ai/test; static web เสิร์ฟผ่าน ServeDir
- แคชเปลี่ยนจากไฟล์ .cache/*.json → SQLite (WAL) kv+meta; แคชชื่อ asset 30 วัน (disp_t/disp_e)
- แก้บั๊กสำคัญ: Yahoo epoch ms, Binance string ตัวเลข (f64_of), SOL tf 0 point, BTC priorClose=0, multiple chart results — unit test 4 ตัวผ่าน
- AI: /api/ai/one + /api/ai/test server-side, creds จาก env (AINS_AI_BASE/KEY/MODEL) หรือ POST body — providers deepseek/openrouter/ollama
- Port: 6767 ถูก container อื่นใช้ → run แบบ -p 6790:6767 (container 6767 เสมอ, host ผ่าน AINS_PORT default 6790) — --restart unless-stopped, ชื่อ container asset-insight-nexus
- Frontend: API ชี้ same-origin, gen รูปถูกตัดออกหมด — ภาพ asset ใช้ pre-gen ใน /art เท่านั้น
- Auto ชื่อ asset ตอนเพิ่ม: พิมพ์ symbol → debounce 420ms → /api/quote (fallback /api/search) → "✓ ชื่อ · สกุลเงิน" สีเขียว + เติมช่องชื่ออัตโนมัติ; watch-add ขอบเขียว + tooltip
- v41/v42: transition — riseIn การ์ด/โซน, hover ยกแถว/ปุ่ม, active กดยุบ, modal spring
- ทดสอบใน container: PTT/AAPL/BTC/SOL/ETH/ทอง/news/search ครบ
- v43: ลดความสว่างพื้นหลัง 30% — #363243 → #393448 → #353142 + glow ลด 30% → docker cp แล้ว
- v44: ลดความสว่างพื้นหลังอีก 30% — `#26232f` → `#282432` → `#25222e` + glow dim 30% → docker cp แล้ว
- v45: ลดความสว่างอีก 30% — `#1b1921` → `#1c1923` → `#1a1820` + glow dim 30% → docker cp แล้ว
- v46: คงความมืด v45 แต่เทสีโทน navbar เข้าไป — `linear-gradient(120deg,#241230 0%,#250f37 42%,#0d2a41 100%)` (ม่วง→คราม→น้ำเงิน ทิศเดียวกับ navbar) + glow ม่วง/ชมพู/น้ำเงินตาม palette → docker cp แล้ว
## Smart Add Flow (v47-48) — ฟอร์มเพิ่มสินทรัพย์แบบ 3 คลิกจบ (2026-12-29, รอบ 24)
- แทนฟอร์ม 8 ช่องเดิม: openAdd/assetFormHTML/bindAssetForm ถูกลบ → openSmartAdd(watchMode) + smartAddHTML + wireSmartAdd (openEdit เขียนใหม่เป็น compact edit 4 ช่อง)
- ขั้น 1 `#fSmartSym`: ค้นหาอัจฉริยะ 1 ช่อง → debounce 420ms → /api/search (Yahoo) → การ์ดผลลัพธ์ (ไอคอนสีตามตลาด + ticker/ชื่อ + badge-skew ตลาด·สกุลเงิน) → ถ้าไม่เจอมีปุ่ม "＋ เพิ่มสินทรัพย์กำหนดเอง" (เปิด fSmartCust: symbol + ตลาด 6 ตัว + ccy) + fallback quote ทีเดียวตอนไม่เจอ
- ขั้น 2 `#fSelCard`: Summary Card ล็อกชื่อ/ตลาด/สกุลเงิน/ราคา live (spinner → $343.76) → เหลือกรอกแค่ จำนวนที่ถือ + ต้นทุน (segmented toggle ต้นทุนเฉลี่ย/ต้นทุนรวม, คำนวณฝั่งตรงข้ามให้สด: "= ฿1,900.00 ต้นทุนรวม" / "≈ ฿19.0000 ต่อหน่วย", ปุ่มข้าม "ยังไม่ระบุต้นทุน")
- ขั้น 3 ซ่อน `#fAdvToggleRow`: ▾ ตั้งค่าขั้นสูง (ราคา override + checkbox manual-only + หมายเหตุ) พับไว้, กางอัตโนมัติถ้า Feed error (fAdvNote ⚠)
- Sticky footer: ยกเลิก/บันทึก ติดล่าง modal, ปุ่มบันทึก disabled + ข้อความแนะนำจนกว่าจะมีสินทรัพย์+จำนวน (watch mode: แค่เลือกสินทรัพย์ก็พอ)
- Watch mode: openSmartAdd(true) — ไม่มี qty/cost, กดบันทึก push watchlist + getQuote + ensureSpark
- แก้บั๊ก: artOf/findCachedArt/artForDetail โดนลบตอน clean legacy region → restore แล้ว (avatar/detail banner กลับมาทำงาน), apiOnline ยัง false ตอน boot → runSearch pingApi() เองก่อน
- ทดสอบ (browse 1120): AAPL search 6 hits → pick → qty10/avg190 → hint สด → save → assets 3 (AAPL avg190 cost1900), watch NVDA → "ติดตาม NVIDIA Corporation แล้ว", custom path ~ZZZZZZ9 → เปิด fSmartCust (6 ตลาด)
## SQLite: asset/wl sync + AI summary history + provider setups (2026-12-29, รอบ 25)
### Backend (Rust)
- cache.rs: เพิ่มตาราง analytics (id,symbol,market,kind,payload,ts + index) และ methods push_analysis / list_analysis / latest_summaries / get|set_portfolio (portfolio เก็บที่ kv 'portfolio')
- server.rs: /api/portfolio (GET/POST), /api/analysis (GET/POST), /api/analysis/latest, /api/analysis/:symbol/:market, /api/summary (POST body.prompt → server AI → push "ALL/ALL/portfolio_summary"), /api/summary/latest
- API tested: portfolio post/get, analysis post/get by symbol, latest (BTC test row ใช้งานจริง)
### Frontend (web/index.html)
- saveAssets/saveWatch → syncPortfolioToServer (POST /api/portfolio); boot: pullPortfolioFromServer (ถ้า server มีข้อมูลมาแทน localStorage), อัปเดตมากกว่า 1 เครื่องเห็นตรงกัน
- AI ทุกครั้ง (loadNewsAndAi สำเร็จ, Summary หน้าแรก) → POST /api/analysis {symbol,market,kind:summary,payload: parsed ai}
- Detail: กล่อง "🕘 ประวัติการวิเคราะห์" (#dAiHistory) — renderAiHistory ทำงานทุกครั้งที่เปิด detail (แม้ไม่มี AI key) — เช็ค history ได้
- หน้าแรก: โซน "✨ Summary Analyze" (#sumSec) — chips ทุก asset (เต้นตาม색ตลาด) → กดวิเคราะห์ (ใช้ fetchNewsFor + askNewsAnalysis, บันทึก history เอง) → สรุปในตัว; ยังไม่มี key แสดง aiNeed พร้อมลิงก์ตั้งค่า
- v50 Settings → AI: เพิ่ม preset chips DeepSeek/OpenRouter/OpenCode(local 41337)/Ollama(11434) (base+model เติมอัตโนมัติ), label "ชื่อ setup", "💾 บันทึกเป็น setup" → localStorage ain.ai.setups.v1 แสดงการ์ด saved พร้อมปุ่ม ใช้/ลบ (ลบมี confirm)
- ปุ่ม nav tabs เดิมคือแค่ 2 (⟳/settings) เพราะแท็บหลักไม่ได้ใส่ data-tab=home ไว้ → ปิดด้วย dClose; ยังเปิดปิด detail ได้ถูก
- แก้บั๊ก JS: $(".prov-chip",...)/$(".hist-item",...) → $$ (querySelectorAll) — เจ้าเก่ารอบ replacement string $\$ กลายเป็น $ ทำให้แก้ไม่ได้จริง ต้องใช้ () => replacement
- ทดสอบ (browser 1120): chips→DeepSeek base/model เติม; save as→saved row "DeepSeek หลัก…ใช้/ลบ"; ใช้→ป้อนค่า; ลบ(accept)→empty; detail BTC→hist 1 แถว 🟢 ดี + เปิดดู verdict/news; summary→3 chips + need-AI
## Smart Add v2 — single-card progressive disclosure (2026-12-29, รอบ 26)
- Backend: broker.rs เพิ่ม clean_yahoo_name (ตัด prefix "TICKER_" ของ Yahoo → PTT_PTT กลายเป็น PTT) + TH_NAMES alias 40 ตัว (PTT→ปตท., CPALL→ซีพี ออลล์ ฯลฯ) + resolve_thai_name ใช้ alias/ล้าง cache เก่า; unit test 6 ผ่าน
- Frontend เขียน openSmartAdd ใหม่ทั้งหมด (smShell ในตัว): .sm-modal width 480px, header แถบเฉียง skewX(-14deg) gradient #7c3aed→#ec4899 ข้อความตั้งตรง, ปุ่ม ✕ ตัดมุม (clip-path), พื้น #140b24 + blur 16
- Step 1: ช่องค้นหาเดียว → skeleton shimmer ระหว่างรอ → การ์ดผลลัพธ์ (symbol ตัวหนา + displayName แยกชัด + badge ตัดเฉียง) → เลือกแล้ว Matched Card (symbol/displayName/SET/badge/ราคา skeleton→฿38.80); ไม่พบ → "＋ เพิ่มสินทรัพย์กำหนดเอง" (symbol+ตลาด 6+ccy)
- Step 2: grid 1fr 1fr — จำนวนที่ถือ | ต้นทุน + segmented toggle ต่อหน่วย/รวม (ink สไลด์ .22s spring), แปลงค่าที่กรอกให้ทันที (35.5 avg × 100 → 3550 tot), helper text "รวมเป็นเงิน ฿3,550.00"/"เฉลี่ยต่อหน่วย ฿35.50", ปุ่ม "ยังไม่ระบุต้นทุน (ถือเฉยๆ)" toggle
- Step 3: accordion ▾ ตั้งค่าขั้นสูง (grid-template-rows 0fr→1fr, ลูกศรหมุน 180°) — ราคา override + checkbox manual + หมายเหตุ; เปิดเองเมื่อ feed error + ป้ายเหลือง "รอดึงราคา" ใน matched card
- Footer sticky + ปุ่มบันทึก chamfer + shine hover + disabled opacity .45 cursor not-allowed; validation จำนวน (border แดง + "ใส่จำนวนที่ถือก่อน")
- Esc/คลิกนอก/cancel → ถ้า dirty (มี sel หรือพิมพ์อะไร) confirm("ปิดหน้าต่างนี้? ข้อมูลที่กรอกไว้จะไม่ถูกบันทึก") ก่อนปิด; ถ้าไม่ dirty ปิดทันที
- Input states: bg #0c0618, border rgba(168,85,247,.25), focus #ec4899 + glow, error #f43f5e; modal animation smIn scale(.95)+translateY(12) cubic-bezier(.16,1,.3,1); bottom sheet mobile ≤640 (radius 22, slide up 40px)
- ทดสอบ 1120: search PTT → 6 hits (PTT.BK/ปตท.) → pick → match card ฿38.80 → qty 100 + cost 35.5 → hint ฿3,550 → save → asset PTT.BK ปตท. qty100 avg35.5 cost3550; error path ZZZQ9 → รอดึงราคา + accordion auto-open; esc dirty → confirm (dismiss คงหน้า, accept ปิด); mobile 390 bottom sheet เต็มกว้าง
- แก้บั๊ก: selCard ต้อง set display="" ใน renderSelCard (ไม่งั้นไม่โชว์), avatar ย่อ symbol ก่อนจุด (PTT ไม่ใช่ PTTB)
## Summary Analyze ย้ายขึ้นก่อนช่องค้นหา + ดีไซน์ใหม่ (2026-12-29, รอบ 27)
- ย้าย `#sumSec` จากใน watch-zone → ระหว่าง overview กับ gsearch-wrap (renderAll ยังเรียก setupSummaryAnalyze ได้เหมือนเดิม)
- ดีไซน์ใหม่ (v52): การ์ด glass แนวมุมขอบม่วง รัศมี 22px gradient rgba(124,58,237,.22)→rgba(236,72,153,.10)→rgba(19,104,206,.16), orb เบลอ 2 จุด, ไอคอน ✦ ทรงตัดมุม gradient, หัวข้อ + tag "AI" + คำอธิบาย, ปุ่ม "✦ วิเคราะห์ภาพรวม" chamfer + shine hover
- chips ใต้หัวข้อ = ทางลัดเจาะลึก (คลิก → openDetail) มีจุดสีตามตลาด
- กดวิเคราะห์ภาพรวม: เรียก fetchNewsFor + askNewsAnalysis ทีละตัว (assets + watchlist) แสดงการ์ดpending → อัปเดตการ์ดทีละใบ (grid 2 คอลัมน์ desktop / 1 มือถือ) มี pill สถานะ (🟢 ดี / 🟡 กลาง / 🔴 เสี่ยง), verdict_reason, news_summary, เวลาอัปเดต, "เจาะลึก →"; บันทึก /api/analysis ทุกตัว
- เปิดหน้าเว็บ: sumLoadLatest ดึง /api/analysis/latest มาแสดงผลล่าสุดของแต่ละตัว (ไม่ต้องกดวิเคราะห์ซ้ำ); ไม่มีข้อมูล → empty state "ยังไม่มีผลวิเคราะห์ — กด ✦ วิเคราะห์ภาพรวม"
- ไม่มี AI key → กดแล้วขึ้น need-AI (ลิงก์ไปหน้า Settings)
- ทดสอบ 1120 + 390: section อยู่หลัง overview ก่อน search, 3 chips, ปุ่ม, การ์ด 3 ใบสถานะต่างกัน, คลิกการ์ด → detail (ปตท.), มือถือ 362px 1 คอลัมน์, ไม่มี overflow; ล้างแถว analytics ทดสอบออกจาก sqlite แล้ว (container restart → latest []) 
- แก้ OpenCode preset (เดิมเป็น URL ปลอม localhost:41337) → ชี้ OpenCode Console จริง: base https://opencode.ai/inference/openai/v1, model deepseek-v4.1-flash, ชิป改名 "🧩 OpenCode Console"
  - API key จาก https://opencode.ai/console → account menu → API keys → personal key (oc_sk_…, แสดงครั้งเดียว); ต้องมี credits หรือ Go subscription — free-tier models ใช้ได้เฉพาะใน OpenCode (client อื่นโดน 403)
- v53: กดชิป provider → เติม Base URL + Model + เปลี่ยน placeholder API key ตามเจ้า (sk- / sk-or-v1- / oc_sk_ / ollama) + แสดง note เขียว "✓ เติม Base URL และ Model ของ … ให้แล้ว"; ตอน boot ถ้ามี config ที่ตรง provider จะไฮไลต์ชิป + note "ผู้ให้บริการปัจจุบัน: …"
- เพิ่ม Cache-Control: no-cache, must-revalidate (tower-http set-header feature) ให้ทุก response → เบราว์เซอร์ไม่ค้าง JS เก่า (สาเหตุที่ผู้ใช้เห็นชิปไม่ทำงาน)
- แก้บั๊กซ้ำ: string replace มี `$$` → กลายเป็น `$` (ใช้ tools.edit แทน)
## Settings page HUD redesign + Model auto-list + SQLite panel (2026-12-29, รอบ 28)
- Backend: /api/db/stats (path, size, kv/meta/analytics rows, portfolio assets/watch, saved_at, version), /api/db/dump (JSON dump: portfolio+analytics+kv, Content-Disposition attachment), /api/ai/models?provider= (static lists; opencode ดึง live จาก opencode.ai/inference/v1/models กรอง recommended_api=chat-completions cache 600s) — แก้ deadlock: dump() ต้องไม่เรียก get_portfolio() ซ้ำ lock
- Backend AI relay: /api/ai/one รับ messages array + temperature/max_tokens; call_chat_messages() คืน {ok,text} หรือ {error}; ai_test ใช้ตัวเดียวกัน → frontend callAI ผ่าน backend ก่อน (fallback direct) และปุ่มทดสอบผ่าน /api/ai/test → แก้ CORS ของ opencode.ai (401 Invalid credential เมื่อใช้ key ปลอม = ทำงานถูก)
- Settings redesign (v54): การ์ด 3 ใบ หัวเป็นแถบเฉียง skewX(-14deg) gradient ม่วง→ชมพู + tag ขวา + stagger entry (.04/.16/.28s); AI card กว้างเต็มแถวบน ≥900px
- Provider segmented bar: sliding ink (วัด offsetLeft/width ของปุ่มใน JS) + LED "Ready/Local" บนปุ่มที่ active; iPad ใช้ arg เดียวกัน
- Model: field มี datalist (28 models จาก opencode live; 2/5/5 static สำหรับ deepseek/openrouter/ollama) + hint "N models — คลิกช่องเพื่อเลือก หรือพิมพ์เองได้"; กดชิป provider → เติม base+model และ model list
- Sweep: กดชิปแล้ว .sweep-wrap::after วิ่งผ่าน Base URL + Model 0.72s
- API key: ปุ่ม 👁 (fade/blur transition) + 📋 copy; security chip 🔐
- Saved profiles strip เหนือฟอร์ม (ซ่อนถ้าไม่มี) การ์ดตัดมุม + จุดสี + ✕ ลบ + ไฮไลต์ active
- Data panel (ขวา): db stats 5 tiles (SQLite path/size, asset ใน sqlite, ประวัติ AI, client, ซิงก์ล่าสุด), ปุ่ม ส่งออก/นำเข้า json (client), Dump data (json) + รีเฟรชสถานะ, danger zone 🔴 ล้างทั้งหมด (#f43f5e chamfer)
- Howto: stepper 5 ขั้น (เลขเอียง skewX(-9deg)) + ปุ่ม กลับหน้าหลัก / ตรวจ assist (ping /api/health → toast)
- Test button pulse: .testing scanline → .ok/.fail กระพริบ 2 ครั้งแล้วรีเซต
- ทดสอบ 1120/390: settings เปิด, chip → base+model+28 models+datalist, note เขียว, saved strip, eye toggle, test → 401 message, dump 200 attachment, layout 2 คอลัมน์ desktop / 1 มือถือ ไม่ overflow
- ย้ายช่อง API Key ขึ้นก่อน Model ใน Settings AI (Base URL → API Key → sec-chip → Model → ชื่อ setup) — ช่วยให้ผู้ใช้ใส่ key ก่อนแล้วรายการ model live (เช่น DeepSeek /models) ถึงจะมา
- /api/ai/models รับ POST {provider, base, key} → ยิง {base}/models จริง (OpenRouter live 491, OpenCode 28, DeepSeek ต้องมี key), fallback static; frontend cache 2 นาที + refetch ตอนพิมพ์ key (700ms debounce) หรือโฟกัสช่อง Model
- แก้บั๊กลบ asset ไม่ได้: ตอน splice บล็อก smart-add ก่อนหน้า ทำ `removeAsset`, `removeWatch`, `openEdit` หลุดไปด้วย (openRowMenu เรียกฟังก์ชันที่ไม่มี → ReferenceError) — กู้คืนทั้ง 3 ฟังก์ชัน (edit modal ใช้ sm-field/sm-input รูปแบบใหม่), audit ฟังก์ชันที่เรียกแต่ไม่定義แล้วเหลือแต่คำในสตริง
## กองทุนไทย + กระเป๋าเงินสด + เงินปันผล/ปฏิทิน (2026-12-29, รอบ 29)
### ตอบคำถาม KT-JEPQ
- KT-JEPQ = กองทุนรวมไทย KTAM (ไม่ใช่หุ้น/ETF) — ไม่มีใน Yahoo; ใช้ aslan.ai เป็นแหล่ง (หน้า SPA มี NAV 9.8993; API ที่เปิดโล่งคือ GET https://aslan.ai/api/chart/{slug}?range=… คืน OHLC series ฟรีไม่มี key, slug ตรวจจากหน้าจริง)
- ตอบผู้ใช้แล้ว: SEC Open API 401 ต้องสมัคร key; aslan ใช้ได้เลย; สรุปตัดสินใจตามที่ตอบ

### Backend (Rust)
- MARKET ใหม่ "FUND" (กองทุนรวมไทย): lookup/quote → funds::fund_probe (aslan chart 6m → price/name/ts), lookup_tf → fund_points (range mapping 1h/4h/15d→1m, 1d→3m, 1w→6m…), search_ep fallback probe slug [A-Z0-9-]{3,14} ถ้า yahoo ได้ 0
- funds::fund_name ไล่ทุก occurrence ของ sk-sticky-name ในหน้า aslan (มี CSS .sk-sticky-name {…} หลอก) → เอาอันที่ยาว ≤120 อักขระ ไม่มีวงเล็บปีกกา; html_decode ใช้ char::from_u32(34/39) กัน quote ชน (บั๊กตอนเขียนครั้งแรกแก้หลายรอบ)
- Dividends: ตาราง dividends (id, symbol, market, ex_date, pay_date, amount, ccy, source, note, ts) + methods push/list/delete/clear_yahoo (list ใช้ struct Row แก้ borrow; note DB path data/ain.db); routes /api/divs GET/POST, /api/divs/:sym/:mkt GET, refresh (Yahoo events=div 5 ปี, dedupe, source=yahoo), forecast (gap เฉลี่ย 2 งวดล่าสุด → next_ex/pay, avg_amount, confidence by history count), DELETE /api/divs/:id
- /api/divs/ai-find (POST): ให้ AI (LLM ที่ตั้งไว้ หรือ env AINS_AI_*) ตอบ JSON ประวัติปันผล ({dividends:[{ex_date,pay_date,amount,ccy,note}],summary}) → strip fence ด้วย b…{…b} → dedupe by ex_date → save source=ai; divai.rs รองรับ raw string prompt
- ทดสอบ API: KT-JEPQ search/quote 9.4797 source aslan; AAPL refresh ได้ 20 รายการ (0.22-0.27 USD); forecast confidence high avg 0.25; PTT refresh ได้ (1.40 THB/งวด) + forecast next 4 มี.ค. 2570 (j jub แสดง)
### Frontend (v55-v56)
- หน้าแรก: HTML 2 แถบใหม่ระหว่าง summary กับ search — `#cashSec` กระเป๋าเงินสด (label/ccy/amount, THB/USD/JPY/CNY/HKD/USDT, คำนวณ ≈฿, รวมทั้งหมด, ปุ่ม ＋ กระเป๋า/แก้/ลบ; cashWallets เก็บ ain.cash.v1) และ `#divSec` เงินปันผลกำลังจะมา (XD badge + ชื่อ/qty/คาดต่อหน่วย → ฿ยอดรวม, มือ re-boot; เรียงตามวันจ่าย, กด → openDetail)
- Overview: มูลค่ารวม += cashTHB() (฿170,630 กับ wallet $1,500) 
- Detail: แถบ 💰 เงินปันผล (p.d. forecast card XD 4 มี.ค. 2570 → ฿530 จาก 500 หน่วย, ประวัติล่าสุด 10 รายการ source tags Yahoo/AI/มือ, ปุ่ม ⟳ ดึง / ✦ AI หา / ＋ เพิ่มมือ modal date+amount)
- แก้บั๊ก: \$(...) ใน code ที่เขียนใหม่ (data-cash/d-div-row .forEach) → \$\$ เหมือนเดิม (replacement string JS); stray } ใน guessMarket; d-div-sec HTML ต้องใส่ใน detail template รอบที่สอง (รอบแรกแก้ CSS)
- ทดสอบ 1120 + 390: cash modal 6 ccy, smart add KT-JEPQ → พบ 1 hit FUND·THB → qty 1000/9.7 → hint ฿9,700 → save symbol KT-JEPQ market FUND; mobile ไม่ overflow (390×2443)
## จัดหน้าใหม่: overview → search → assets + Summary แถบยุบ/กาง + การเงินล่างสุด (2026-12-29, รอบ 30, v57)
### สิ่งที่เปลี่ยน
- HTML `#page-home .dash-card` ลำดับใหม่: overview → `#sumSec` (แถบยุบ) → `.gsearch-wrap` → `.home-cols` (holdings+watchlist) → `#finZone` ([`#cashSec` | `#divSec`] เคียงกัน desktop, ซ้อน mobile)
- Summary Analyze: ปุ่ม `#sumToggle` (กาง/ยุบ, aria-expanded) + `.sum-count` ("N สินทรัพย์") ใน h3; default **ยุบ** (`localStorage['ain.sum.collapsed.v1']` = "1"), ยุบแล้วเหลือแถบ gradient เฉียงสูง ~51px (mobile 44px) ซ่อน chips/body/subtitle/orbs; ปุ่ม `#sumGoAll` ยุบ shows "✦ วิเคราะห์" (short) และกดแล้วขยายเองใน sumAnalyzeAll; helper `sumIsCollapsed/applySumCollapsed/toggleSumCollapsed`
- บั๊กที่แก้: บนมือถือ `.sum-go{width:100%}` (media เดิม) ทำให้ปุ่มกินเต็มและ title หุบเป็น 0 → ตั้ง `width:auto;flex:0 0 auto` ใน `.sum-sec.collapsed .sum-go`; `.sum-titles` expanded บน mobile ใช้ `flex:1 1 150px` ให้ toggle อยู่แถวเดียวกับหัว
- เงินสด: `renderOverview` เพิ่มชิป `button.ov-tile#ovCashChip` ("💵 เงินสด ฿..." ซ่อนถ้า 0) + `#ovTiles.has-cash` → 3 คอลัมน์ (>=861px); กดชิป → smooth scroll ไป `#cashSec` + คลาส `.flash` (animation finFlash)
- CSS v57: `.fin-zone{display:grid;grid-template-columns:repeat(auto-fit,minmax(330px,1fr))}` margins 6/22/24; `.fin-zone .cash-id{flex:1 1 110px}` `.cash-amt/.cash-thb{flex-basis:96px}` (mobile 86px); media ≤860 fin-zone 1 คอลัมน์ margin 4/14/18; ≤520 ซ่อน tag/count + toggle text
- ทดสอบ 1120×900: overview 114–508, sum bar 518–569 (h 51), search 570–636 → เห็น search ในจอแรก; holdings 636; fin 1444 (cash 236 / div 144). ยุบ/กาง + persist reload ผ่าน; goAll ตอนยุบขยาย+ขึ้น need-AI; ชิปเงินสด scrollY 884 flash=true. 390: sw=390, sum h 44, fin 1 คอลัมน์, ช่อง search + holdings อยู่ในจอแรก
## แก้บั๊กราคาไม่อัปเดต (2026-12-30)
- อาการ: ทุก asset ใช้ราคาที่กรอกเอง (manual) หรือ "รอราคา" แม้ backend /api/quote จะคืนราคา
- สาเหตุ: frontend `livePrice()` / `quoteOf()` อ่าน key `market|symbol|quote||` (|| เกิน 1 ตัว) แต่ `getQuote()` เก็บด้วย `market|symbol|quote|` → cache lookup ไม่ pernah hit → livePrice=null → priceOf ตกไปใช้ manualPrice
- แก้: เปลี่ยน `|quote||` → `|quote|` 2 จุด; label ช่องกรอกราคาเองเป็น "ราคาปัจจุบัน (กรอกเอง — ไม่บังคับ)" + placeholder "เว้นว่าง = ...อัตโนมัติ"
- ทดสอบ: BTC live 48194.86, KT-JEPQ 9.4797 (aslan), GOOG80.BK 4.86, SNDK80.BK 2.36, RKLB80.BK 1.86 — แสดงราคา+% วันนี้ครบ (manualPrice เดิมถูก live ทับ ตาม priceOf)

## KT-JEPQ Auto-redemption + แก้/ลบปันผล + AI Chat (2026-12-30, รอบ 31, v58)
### Backend
- `funds::forecast_next`: roll `next_ex` ไปข้างหน้าถ้าเลย now แล้ว (guard 400), `pay_lag_days` = median(pay-ex) จากประวัติ (default 7), `avg_amount` ปัด 4 ตำแหน่ง; เพิ่ม `pay_lag_days` ในผล
- `cache.rs`: `Store::update_div(id, ex, pay, amount, ccy, note)`; `server.rs`: `divs_update` → `PUT /api/divs/:id` (route `.route("/api/divs/:id", delete(divs_delete).put(divs_update))`)
- Seed KT-JEPQ/FUND (source `autored`): id 31 = 14 ต.ค. 2569 0.0606352839 (จ่าย 20 ต.ค.), id 32 = 10 พ.ย. 2569 0.0957625482 (จ่าย 16 พ.ย.); forecast → next_ex 3 ม.ค. 2570, pay 9 ม.ค. 2570, interval 27 วัน, avg 0.0782 (high)
- build image `asset-insight-rs:local` + recreate container 6790→6767 (mount data)
### Frontend (v58)
- `estDivAmount` คืน `isAR` (ทุก record source=autored) → การ์ดหน้าแรก `#divSec` badge `AR` + mini-tag Auto-redemption + "ลดจำนวนหน่วย"; หัวข้อ "เงินปันผล & รับซื้อคืนอัตโนมัติ"
- `renderDivDetail` เขียนใหม่: ตรวจ source autored → h5 "🔁 รับซื้อคืนหน่วยอัตโนมัติ (Auto-redemption)", badge AR, ยอดต่อหน่วย + รวม + "≈ ลด X หน่วย" (= total/NAV), note เตือน (ไม่ใช่เงินปันผล, ≤12 ครั้ง/ปี, FX 0%, เงินต้นอาจลดลง), ประวัติ 14 รายการล่าสุด reverse พร้อมปุ่ม ✏️/🗑
- `openDivModal(a, rec, onDone)`: เพิ่ม/แก้ไข/ลบรายการเอง (ประเภท เงินปันผล/Auto-redemption, วันที่ XD/AR, วันจ่าย, จำนวน/หน่วย, หมายเหตุ) → POST/PUT/DELETE /api/divs; ปุ่ม ⟳ ดึง ซ่อนเมื่อ market=FUND
- AI Chat: FAB `.ai-chat-fab#aiChatFab` ("✦ ถาม AI") + แผง `#aiChatOv/.ai-chat-panel` (desktop ขวา 430px, mobile bottom sheet 86vh) — header, msgs, chips 5 ข้อ (สรุปพอร์ต/ปันผล/ความเสี่ยง/ต้นทุน/วิธีแก้ข้อมูล), textarea Enter ส่ง, 🧹 ล้าง
- `chatSystemPrompt()` = กติกาไทย + ข้อมูลพอร์ตสด (สินทรัพย์ ราคา ต้นทุน P&L watchlist เงินสด ปันผล/AR คาดการณ์); ประวัติเก็บ `localStorage['ain.chat.v1']` (40 ข้อความล่าสุด); เรียกผ่าน `callAI` (messages → /api/ai/one → provider); ไม่มีคีย์ → ตอบ err แนะนำไปตั้งค่า
- CSS v58: .df-badge.ar, .d-ar-note, .div-badge.ar, .dh-pay/.dh-acts/.dh-btn, .ai-chat-* + media ≤640 (bottom sheet)
- ทดสอบ 1120×900 + 390×844: หน้าแรก AR row KT-JEPQ (3 ม.ค. 2570 ฿2,149.51 ลดจำนวนหน่วย) ถูก, detail AR heading/forecast/history 2 รอบ/ปุ่ม ไม่มี ⟳, add modal ประเภท+บันทึก+ลบ(temp id 33) ผ่าน, edit note ผ่าน (restore แล้ว), chat เปิด/ส่ง/ไม่มีคีย์/มีคีย์(stub) context มี KT-JEPQ+Auto-redemption (sys ~2521 ตัว), mobile sheet 390×726 ไม่ overflow; ปิด tab + cleanup localStorage แล้ว


## v59 — cache ข่าว/AI 1 เดือน, แท็บวิเคราะห์พอร์ตในแชท, ปันผล/เงินสด + ledger, ปรับ detail, โลโก้ (2026-12-30, รอบ 32)
### Backend (build image ใหม่ + recreate container แล้ว)
- `src/cache.rs`: ตาราง `ledger(id, ts, kind, symbol, market, ccy, amount, amount_thb, wallet_id, ref, note, meta)` + index; `delete_analysis(id)`; `push_ledger` (dedupe ref → `already_recorded`), `list_ledger(limit)`, `delete_ledger(id)`; `stats`/`dump` เพิ่ม dividends, ledger
- `src/server.rs`: `DELETE /api/analysis/:id`; `GET/POST /api/ledger`, `DELETE /api/ledger/:id`; `GET /api/fundctx/:symbol`
- `src/broker.rs`: FUND range map (`f1m`→1m, `f3m|3m|1d|15d|1h|4h`→3m, `f6m`→6m, `f1y`→1y, `fall`→5y); Yahoo query1 → fallback query2
- `src/funds.rs`: `fund_ctx` — parent (suffix หลัง '-', np. JEPQ) ราคา/เปลี่ยน%, yieldTTM% + ปันผลรวม/จำนวน 12 เดือน (Yahoo chart 1y/1mo events=div), FX ผ่าน `fx_impact` (Binance USDTTHB klines 1d/1w) → `fx{code,rate,change1mPct,change3mPct}`; แคช kv `fundctx|<SYM>` 6 ชม.
- `cargo test --release` 6 passed
### Frontend
- **A cache**: `loadNewsAndAi` ตรวจ `GET /api/analysis/:sym/:mkt?kind=summary&limit=1` ก่อน — อายุ ≤30 วัน (`AI_TTL_SEC`) → restore `st.ai` + `st.news` จาก `payload.news_items`, แสดง bar "⚡ ใช้ผลวิเคราะห์ที่บันทึกไว้เมื่อ …" ไม่เรียก AI; เก่าเกิน → `st.aiExpired`, fetch ข่าวใหม่ + วิเคราะห์ใหม่ (ไม่มีคีย์ → notice หมดอายุ + aiNeedHTML); ตอน save แนบ `news_items` (title/link/source/published/ts/snippet) ใน payload; `sumAnalyzeAll` ก็บันทึก `news_items` + ใช้ `defaultTfForMarket`; ถ้า cache ไม่มีข่าว → fetchNewsFor แสดงข่าวสดแยก
- **A history**: `renderAiHistory` ปุ่ม 🗑 `.hist-del` → DELETE (confirm), badge "กำลังใช้"/"หมดอายุ" (>30 วัน)
- **B**: `#sumSec` ย้ายออกจาก `#page-home` → `#aiChatPaneSum` ใน `#aiChatPanel`; แท็บ `#aiChatTabs` (💬 แชท / ✦ วิเคราะห์พอร์ต), `chatSetTab` (`.on`, auto ขยาย sum ที่ยุบ, เรียก setupSummaryAnalyze)
- **C ledger**: การ์ด `#ledgerSec` ใน `#page-home` ใต้ #finZone (`#ledgerTotal`, `#ledgerList`, 20 รายการ, ปุ่มลบ); `loadLedger/renderLedger/ledgerAdd/ledgerIncomeTHB`; `renderCash` + ปุ่ม 💸 ลงทุน từกระเป๋า → `openSmartAdd(false, walletId)` หักเงิน + ledger `buy`; `openRecvDivModal` รับปันผล/AR เข้ากระเป๋า (เลือก wallet, FX, AR ลด qty+cost ตามสัดส่วน) → ledger `dividend`/`autored` ref `div:<id>` meta units/gain_thb; ปุ่ม `.dh-rec` ในประวัติปันผล (✓ รับแล้ว)
- **P&L**: `pnl = pnlPrice + ledgerIncomeTHB()` (dividend = amount_thb, autored = meta.gain_thb) — realized income ไม่บวกซ้ำกับกำไรราคา; tile "ปันผล/รับซื้อคืน (รับแล้ว)" แสดงเมื่อ |income|>0.005
- **D detail**: banner 238px object-position center 22% + gradient scrim; "中点"→"ค่ากลาง"; ลบ tile "🔮 คาดเดาอีก 3 เดือน" ซ้ำ (เหลือ forecast-box เดียว); FUND: tf 1/3/6 เดือน/1 ปี/ทั้งหมด (`tfsForMarket/defaultTfForMarket`), `lookup_tf` ฝั่งหลังบ้าน; `calcIndicators` (EMA/SMA 20/50/200, RSI14 Wilder, แนวรับ/แนวต้าน 30 แท่ง); `drawChart` วาด EMA20/50/200, แนวรับ/ต้าน (เส้นประ+ป้าย), เส้นประต้นทุนเฉลี่ย + label, legend; `#dTechSec` 4 การ์ด (MA/EMA, RSI14+bar, แนวรับ/ต้าน, ต้นทุน); `#dFundSec` 4 การ์ด (NAV, กองทุนแม่, Yield TTM, FX USD→THB) + note; graph meta chips; ส่ง indicator จริง + fund ctx + ปันผล/AR เข้า prompt `askNewsAnalysis` + ห้ามใช้ตัวอักษรจีน/ห้ามบอกไม่มีข้อมูล RSI/SMA; `dateFmt` รองรับ tf f*
- **Logo**: `web/art/logo.svg` (gradient ม่วง→น้ำเงิน, เส้นกราฟขาว, ดาวทอง) — favicon + apple-touch-icon + theme-color #46178F; `.brand-logo` ใช้ logo.svg?v=1; favicon 200 image/svg+xml
- CSS v59: .d-banner, .ai-cache-bar, .ai-chat-tabs/.act-tab/.ai-chat-pane/.ai-sum-tip, .tech-card/.tech-rsi-bar/.tech-legend/.d-tech-src/.tl-dot, .fund-card/.fund-note, .ledger-*, .cash-invest, .dh-rec/.dh-done, .hist-del/.hist-old/.hist-on, .sm-fund-note, .recv-box, mobile d-banner 210px
### ทดสอบ (browse 1280×763 + 390×844)
- cache: เปิด GOOG80.BK ครั้งแรกยิง AI 1 ครั้ง (prompt มี EMA20/ห้ามจีน) → reopen ใช้ cache ไม่ยิง AI (0 ครั้ง), bar แสดง, ข่าว 12 รายการ; จำลอง ts เก่า 31 วัน → วิเคราะห์ใหม่ (stub 1 ครั้ง); ปุ่ม 🗑 ลบประวัติแล้ว API หายจริง (ลบแถวทดสอบออกหมดแล้ว analytics=0, ledger=0)
- sumSec อยู่ในแชทแท็บ "วิเคราะห์พอร์ต" (desktop 430 panel / sum 405; mobile 390/366, 2 คอลัมน์ tech/fund 153px), ไม่มีในหน้าแรก
- รับ AR KT-JEPQ: qty 27487.2836→27209.611, cost ลดตามสัดส่วน avg เท่าเดิม, เงินเข้า THB +2632.25, ledger id1, ◉ done; รับปันผล TESTCASH 100×2 → +200 THB ledger id3; 💸 ลงทุน: เงินไม่พอขึ้น error, สำคัญ 500 THB → wallet 1632.25 + ledger buy id2; reset ข้อมูลทดสอบ (KT-JEPQ กลับค่าเดิม, ลบ TESTCASH, wallet THB 0/USD 1500, ลบ ledger/div34) แล้ว
- detail KT-JEPQ: tf 1/3/6 เดือน/1 ปี/ทั้งหมด, fundctx JEPQ $55.47 yield 12.69% FX 33.97 (+0.65% 3ด), ไม่มี "中点", tiles 3 + forecast-box 1; GOOG80 detail 1 วัน: RSI14 50.8, EMA20 4.799, แนวรับ 4.480/ต้าน 5.000, ต้นทุน 5.043 (-4.0%)
- หมายเหตุ: ราคา Yahoo 429 บ่อย → fundctx อาจ found:false ชั่วคราว; ยังไม่มี API key จริง (ทดสอบ AI ด้วย stub)


## แก้ข่าว BTC กองเยอะ + ซ่อนปันผล/assets ไม่มีปันผล (2026-12-30, รอบ 33)
- ข่าว (backend \`news.rs\`): query คริปโตเปลี่ยนเป็นคำหลักในเครื่องหมายคำพูด (\`"bitcoin"\` แทน \`bitcoin crypto\`), อ่าน \`<source>\` จาก RSS (เมื่อก่อน source ว่าง), แปลง \`&nbsp;\` + ตัด snippet ที่ซ้ำ title/source, กรองข่าว junk (prediction market/price range on … EST), dedupe หัวข่าวซ้ำด้วย token Jaccard ≥0.55, กรอง relevance ว่าต้องมีคำหลัก (bitcoin/btc, ethereum/eth, …) — ถ้าเหลือ <4 ค่อยเติม fallback; \`/api/news\` ยังคืน 12 ข่าว, ดึง 10 นาที (ล้าง kv \`n|%\` แล้ว)
- ข่าว (frontend \`renderNewsList\`): แสดงเริ่มต้น 5 ข่าว + ปุ่ม \`.news-more\` "▾ แสดงข่าวเพิ่ม (อีก N)" / "▴ ย่อข่าว"; \`cleanNewsSnippet\` ซ่อน snippet ที่ซ้ำ title (กัน cache เก่า); source ว่าง → "Google News"
- เงินปันผล detail: \`renderDivDetail\` ซ่อน \`.d-div-sec\` ทั้งส่วนเมื่อไม่มีทั้งประวัติและ forecast (GOLD/CRYPTO ไม่มีปันผล), ปุ่ม \`#dDivShowBtn\` "＋ ปันผล/AR" ในหัวข่าว (แสดงเฉพาะตอนซ่อน) เพื่อเปิดเพิ่มเอง; หน้าแรก \`setupDividends\` ซ่อน \`#divSec\` ทั้งส่วนถ้าไม่มีแถว (ไม่แสดงข้อความว่าง) และไม่โชว์ระหว่างโหลดถ้ามีแถวเดิม
- ทดสอบ: /api/news BTC → 12 ข่าว Bitcoin ล้วน source ครบ snippet ว่าง; browse BTC detail: divSec display none, showBtn แสดง, ข่าว 5 + more → 12, snip 0, source CNBC; กด showBtn → section เปิด + empty hint; KT-JEPQ divSec block + 2 rows แสดงปกติ; หน้าแรก divSec แสดง KT-JEPQ (AR) + GOOG80.BK (XD) ไม่มี BTC; build image + recreate container แล้ว, ปิด tab


## v60 — AI chat ธีม File Share (172.27.64.157:8001) แบบสว่าง + navbar ตรงธีม (2026-12-30, รอบ 34)
- อ่าน CSS/HTML ของ http://172.27.64.157:8001/ (File Share) — โทนม่วง #46178F/#6D3BBF, ฟ้า #1368CE, เหลือง #FFD602, แดง #D6203E, ตัวอักษรเข้ม #2A1A4A, ฟอนต์ Fredoka/Nunito/Sarabun, การ์ดขาวขอบมน 20px + เงา 0 4px 0, ปุ่ม 3D กดจม, navbar gradient 4 จังหวะ + เงา 0 6px 0
- AI chat panel (override ท้าย <style> เฉพาะ #aiChatPanel/.ai-chat-*): พื้นไล่สีอ่อน radial เหลือง/แดง/ฟ้า + linear #f4edff→#edf4ff→#fff4e2 + วงเหลือง/สี่เหลี่ยมม่วงตกแต่ง; header เป็น navbar จิ๋ว gradient เดียวกับ topbar + มุมล่างมน 26px + วงขาว/วงแหวนเหลือง + ป้ายไอคอนเหลือง rotate(-4deg); ชื่อ "Nex AI <span class=ach-hl>Chat</span>" (Chat สีเหลือง); ปุ่ม 🧹/✕ กลมขาว 3D
- tabs เป็น segmented pill ขาว (active gradient ม่วง 3D); chat bubbles: user ม่วง gradient ขาว, assistant การ์ดขาวขอบ #EFEAF8 เงา; chips ป้ายขาวขอบ #E6DFF4; input ขาวขอบ 1.5px + focus ม่วง; send ปุ่มม่วง 3D; กำหนดตัวแปร --ink/--muted/--faint/--line/--purple* ใหม่ใน .ai-chat-panel เพราะ :root ของแอปเป็นธีมมืด (แก้ตัวหนังสือใน sum pane จมหาย)
- pane "วิเคราะห์พอร์ต" (sumSec) ในแชทเป็นธีมขาว: การ์ด sum-card ขาว, ปุ่มวิเคราะห์ภาพรวมสีฟ้า #1368CE, sum-ic เหลือง, pills/sc-pill/ปุ่ม toggle/chips เป็นธีมสว่างทั้งหมด
- FAB ถาม AI เปลี่ยนเป็นม่วง 3D + ดาวเหลือง; mobile bottom sheet 88vh radius 26px 26px 0 0
- Navbar (ไม่แก้โครง HTML): gradient ตรง File Share 4 จังหวะ, border-radius 0 0 28px 28px, box-shadow 0 6px 0 rgba(42,14,94,.22) + 0 16px 34px, ::before วงกลมขาวขวาบน, ::after วงแหวนเหลืองซ้าย 32% ล่าง (เอาสี่เหลี่ยมเหลืองที่ล้นมุมขวาล่างออก), โลโก้ rotate(-4deg) เงา 3D, กลุ่มขวาโปร่งใส + chip สถานะเป็นป้ายขาวตัวเขียว + ปุ่มกลมขาว 3D
- ทดสอบ browse 1280 + 390: navbar ใหม่ (ป้าย Assist พร้อมขาว, โลโก้เอียง, วงตกแต่งในกรอบ), chat panel พื้นสว่าง/หัว gradient/tabs/bubble ขาว-ม่วง/chips/input, sum pane ตัวหนังสือเข้มอ่านชัด, mobile bottom sheet 390×743 ไม่ overflow; อัปเดต NOTES.md

- ปรับ AI chat กลับเป็นโทนมืด (ตามสั่ง "ไม่ให้สว่าง") — panel พื้นมืดม่วง→น้ำเงิน + radial accent เหลือง/แดง/ฟ้าจาง ๆ, tabs segmented มืด (active ม่วง), bubble ผู้ใช้ม่วง / AI การ์ด rgba ขาว .06 ขอบขาว .10, ตัวหนาสีเหลือง #FFD602, chips ม่วงโปร่ง, input มืด focus ขอบเหลือง, ปุ่มส่งม่วง-star เหลือง, sum pane กลับใช้การ์ดมืดเดิม (accent: sum-ic เหลือง, sum-go ฟ้า #1368CE); header navbar + FAB + navbar หลักคงเดิม; ทดสอบ 1280 ผ่าน
- แก้ sum-sec collapsed ในแชท AI ซ้อนทับ (v60c): จัดแถวเดียว nowrap — ic 30px, h3 13.5px ellipsis, ซ่อน tag/count, toggle เล็ก, sum-go width:auto (ไม่ยืดเต็มเพราะ base width:100%), max-width 60%; ทดสอบ 1280 (title 212px / toggle 47 / go 77) + 390 (title 184 / toggle 25 icon-only / go 77) ไม่ทับ/ไม่ล้น

## v61 — ห้าม AI วิเคราะห์เอง + แก้ผลวิเคราะห์/ข่าวหาย (2026-12-30, รอบ 35)
### สาเหตุที่ข้อมูลหาย (สำคัญ)
- DB เดิมอยู่บน host bind mount (`-v "$PWD/data:/app/data"`): Docker Desktop file sharing (WAL) ไม่ durable — แถวที่เขียนหลัง checkpoint ล่าสุด (เช่น ผลวิเคราะห์ BTC 01:10/01:14) หายเมื่อ container restart/recreate; host `sqlite3` เปิด DB ขณะ container รันทำให้ WAL/shm สองฝั่งไม่ตรงกัน (host เห็น corrupt)
- **แก้: ย้าย DB ไป Docker named volume `ain-data`** → `docker run -d --name asset-insight-nexus -p 6790:6767 -v ain-data:/app/data --restart unless-stopped asset-insight-rs:local`; ย้ายข้อมูลด้วย `curl /api/db/dump` → `POST /api/db/import` (endpoint ใหม่); ทดสอบ POST analysis → `docker restart` → ข้อมูลยังอยู่ (PERSIST id 8 ลบแล้ว)
- ห้ามใช้ host `sqlite3 data/ain.db` กับ DB ที่ container ใช้อยู่ — ใช้ `GET /api/db/dump` / `POST /api/db/import` / `POST /api/db/backup` (VACUUM INTO) แทน; host `data/` เก่าไม่ถูกใช้แล้ว (backup dump ไว้ที่ `data-backup/`)
- endpoint ใหม่: `cache::Store::vacuum_into`, `import_dump`; `server.rs`: `POST /api/db/backup`, `POST /api/db/import`
### AI: ไม่วิเคราะห์อัตโนมัติ
- `loadNewsAndAi(st, force)` เขียนใหม่: เปิด asset (force=false) → เช็ค cache เท่านั้น; มี cache → แสดงผล+ข่าวจาก `news_items` (ถ้าไม่มีข่าวค่อย fetchNewsFor แสดงหัวข่าว); ไม่มี cache → `.ai-idle` "ยังไม่มีผลวิเคราะห์… กดปุ่ม ✦ วิเคราะห์ด้วย AI" + หัวข่าวล่าสุด (ไม่เรียก AI); ไม่มีคีย์ → `aiNeedHTML`
- กดวิเคราะห์เอง (ปุ่มใน idle / `⟳ วิเคราะห์ใหม่` / `[data-ai-rerun]` ใน cache bar) → `force=true`; ไม่มีคีย์ → toast + keep; error → คืนผลเดิม + toast + ปุ่มลองอีกครั้ง; ไม่บันทึกผลว่าง
- cache หมดอายุ >30 วัน: **ยังแสดงผลเดิม + ข่าวเดิม** + bar ส้ม `⏳ เก่าเกิน 1 เดือน … ⟳ วิเคราะห์ใหม่` (ไม่ล้างทิ้ง ไม่วิเคราะห์เอง)
- สาเหตุที่เคย "วิเคราะห์ซ้ำทุกครั้ง": `payload._raw` เป็นสตริงว่าง (โมเดล reasoning ตอบ content ว่าง) → cache deemed invalid; แก้: validCache ต้องมี `_raw` non-empty; backend `call_chat_messages` รองรับ content แบบ array + fallback `reasoning_content`/`reasoning`, ถ้ายังว่างคืน error; default max_tokens 2000 (frontend+backend)
- ทดสอบ browse: เปิด BTC ไม่มี cache → calls 0, idle + ข่าว 5; กดปุ่ม → calls 1, บันทึก, bar + ผล; เปิดซ้ำ → calls 1 (ไม่เรียกใหม่), ข่าว cached 5; จำลองหมดอายุ 31 วัน → แสดงผลเดิม bar ส้ม calls 1; กด ⟳ → calls 2; ไม่มีคีย์ → ai-need + toast ไม่เรียก AI

## v62 — UI cleanup P0/quick wins (2026-12-30, รอบ 36)
- Ledger: ซ่อน `#ledgerSec` ทั้ง section เมื่อไม่มีรายการ (`renderLedger`), `.ledger-total:empty{display:none}` — ไม่มี pill เขียวว่าง; ข้อความรวมเป็น "รายได้ที่รับรู้แล้ว ≈ +฿…"
- Detail: legend กราฟย้ายมาเป็น `#dChartLegend` ใต้แถว meta chips (ที่เดียว, เอา legend ที่ canvas วาดออก), หัวข้อ "อินดิเคเตอร์ทางเทคนิค" (ไทย), การ์ด MA/EMA: `sma25` = SMA(25) จริง (เดิม sma(min(25,n)) ทำให้พิมพ์ "SMA13"), ข้อความ "ข้อมูลยังไม่พอ (ต้อง ≥ 20 แท่ง — มี N แท่ง) · ลองเลือก TF ที่ยาวขึ้น", main "ไม่พอ" แทน "—", มี EMA20 แต่ไม่มี EMA50 → "ยังไม่มี EMA50 (ต้อง ≥ 50 แท่ง)"
- ข้อความ: วิธีใช้ ข้อ 3 → "Summary Analyze อยู่ในแชท AI แท็บ วิเคราะห์พอร์ต"; ลบคำว่า assist.py 4 จุด → "ตรวจสอบว่า backend (Docker container) รันอยู่"
- ชื่อ: header แชท "Nex AI" (ตัดคำ Chat), FAB ยังเป็นปุ่ม "ถาม AI"
- ซ่อน `.ai-sum-tip` (คำอธิบายซ้ำในแท็บวิเคราะห์พอร์ต)
- การ์ดปันผล: ข้อความสั้นลง — qty `fmtNum(qty,2)` (27,487.28), ตัวเลขติดสกุล "฿0.0782/หน่วย"; mobile ≤640: div-row เป็น 2 แถว (badge+ชื่อ+tag / ยอด+หมายเหตุ คั่นเส้นประ), tag nowrap
- Mobile ≤760: ซ่อน sparkline ในแถว holdings/watch, กริด 5 คอลัมน์ `32px 1fr 58px minmax(90px,auto) 24px`, ตัวเลข nowrap
- Mobile ≤640: topbar เหลือแถวเดียว 58px (logo 38, ชื่อ 19px, ซ่อน sub, chip เหลือ "● พร้อม/● ออฟไลน์" ด้วย ::before, icon 32)
- ทดสอบ browse 1280/390: ledgerDisp none, divRow "KT-JEPQ · 27,487.28 หน่วย · คาด ฿0.0782/หน่วย · ลดจำนวนหน่วย", detail h3 ไทย legend 1 อันใต้กราฟ, MA card "ไม่พอ / ข้อมูลยังไม่พอ (ต้อง ≥ 20 แท่ง — มี 13 แท่ง)…"; mobile tbH 58, pf row 72px ครบ 8 แถว, div-row 108px อ่านง่าย, sw=390 ไม่ล้น

## Release v1.0.0 (2026-12-30, รอบ 37)
- ขึ้น GitHub `phatt-am-fueled/asset-insight-nexus` (public) — commit `e61c676`, tag `1.0.0`
- .gitignore: data/, data-backup/, legacy/, target/, .env*, *.db*, *.log ฯลฯ — data ส่วนตัวไม่ขึ้น repo; secret scan ใน staged diff ผ่าน
- Dockerfile: เลิก COPY data เข้า image → mkdir /app/data; compose: named volume ain-data; .dockerignore เพิ่ม data, .env, NOTES.md
- ย้ายรูปเก่าที่ไม่ใช้แล้ว (hero.jpg, watch.jpg, bg-main-opt1/2, bg-hero-silver-old, bg-hero2-opt-v0-old) → legacy/old-art/ (web/art 26M → 17M)
- Cargo 0.1.0 → 1.0.0; README เขียนใหม่ (v1.0.0, named volume, backup API, workflow)
- Branch protection: ruleset protect-main-mr-only (pull_request required_approving_review_count 0, required_review_thread_resolution, deletion, non_fast_forward; bypass_actors = none) — ทดสอบ push ตรงถูกปฏิเสธ (GH013) แล้วreset กลับ
