# Asset Insight Nexus ✦ v1.0.0

A personal investment portfolio dashboard — **Rust backend (axum) + SQLite in Docker**, with a single-file frontend (`web/index.html`) in a dark anime theme. The UI is **bilingual EN/TH** (English by default — switch with the **TH / EN** button in the top-right toolbar; the choice is saved in `localStorage`).

- **Accounts & sessions** — username/password accounts stored in SQLite (`users`, `sessions`), session token kept in the browser so you stay signed in; switch accounts from the header. A **Guest mode** lets you use the app without an account (data stays in the browser only and may be lost). When a guest creates an account they can choose to move their current assets into it.
- **Prices & charts**: Thai · US · Japanese · China/HK stocks (Yahoo) · crypto (Binance → CoinGecko) · gold · Thai mutual funds (FUND: daily NAV, master-fund context, TTM yield, FX impact)
- **Asset type tags** — every asset carries a tag: Stock, DR Stock, Fund, Crypto or Gold
- **Trades linked to wallets** — Buy/Sell on any asset updates quantity, average cost and realized P/L; buys deduct from the selected wallet, sells credit a wallet of your choice (FX converted). Wallets support **Deposit / Withdraw** and per-wallet actions (invest, edit, delete).
- **Dividends & Auto-redemption** — forecast per asset with a **year → month calendar** before the list; when due, receive into a cash wallet with an **editable actual amount** (tax/withholding) — credited to the wallet and recorded in the ledger
- **Portfolio history vs inflation** — daily snapshots of portfolio value, opened from the overview button into a detail page (with linked AI chat) showing portfolio value vs an **8%/yr inflation benchmark**, total return, excess vs inflation, realized trading P/L and a daily snapshot table
- **News + AI analysis** (cached in SQLite, max 1 month — only runs when you click analyze) with Google News RSS search, freshness filter, relevance scoring and smart queries (including Thai DR → underlying US stock)
- **AI Chat (Nex AI)** with asset focus, linked split-view detail + chat on desktop, and a **Menu & Tools** tab (portfolio-wide analysis, quick actions, tools)
- **Settings** — AI provider (DeepSeek / OpenRouter / OpenCode / Ollama) stored per account in the browser; per-account JSON export (`GET /api/account/export`)
- Chart with EMA/SMA, RSI, support/resistance and average cost overlay; indicators panel; dividend forecast & AI dividend finder

## Screenshots

### Portfolio overview · Add asset · Asset detail + linked AI chat

| Portfolio overview                                                | Add asset (search & add)                        | Asset detail + linked AI chat                         |
| ----------------------------------------------------------------- | ----------------------------------------------- | ----------------------------------------------------- |
| ![Portfolio overview](docs/screenshots/01-portfolio-overview.jpg) | ![Add asset](docs/screenshots/02-add-asset.jpg) | ![Asset detail](docs/screenshots/03-asset-detail.jpg) |

### Latest news · Cash & wallets + dividend calendar · Month view

| Latest news                                  | Cash & Wallets + Dividends calendar                                              | Dividends — month view                                           |
| -------------------------------------------- | -------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| ![Latest news](docs/screenshots/04-news.jpg) | ![Cash & wallets and dividends calendar](docs/screenshots/05-cash-dividends.jpg) | ![Dividends month view](docs/screenshots/06-dividends-month.jpg) |

### AI chat · Menu & Tools · Portfolio history detail

| AI chat (Nex AI)                            | Menu & Tools                                        | Portfolio history detail (vs inflation, linked chat)            |
| ------------------------------------------- | --------------------------------------------------- | --------------------------------------------------------------- |
| ![AI chat](docs/screenshots/07-ai-chat.jpg) | ![Menu & Tools](docs/screenshots/08-menu-tools.jpg) | ![Portfolio history](docs/screenshots/09-portfolio-history.jpg) |

### Settings · Language switch · Guest mode

| Settings                                      | Language switch (TH / EN)                               | Guest mode (no account)                           |
| --------------------------------------------- | ------------------------------------------------------- | ------------------------------------------------- |
| ![Settings](docs/screenshots/10-settings.jpg) | ![Language switch](docs/screenshots/11-language-th.jpg) | ![Guest mode](docs/screenshots/12-guest-mode.jpg) |

## Run with Docker (recommended)

```sh
docker build -t asset-insight-rs:local .
docker run -d --name asset-insight-nexus \
  -p 6790:6767 \
  -v ain-data:/app/data \
  --restart unless-stopped \
  asset-insight-rs:local
# open http://localhost:6790
```

- Change the port: edit the host number `6790` (inside the container it is always 6767).
- **Do not use a bind mount `./data:/app/data`** — Docker Desktop (macOS) does not persist SQLite WAL durably that way (data can be lost when the container restarts). Use the named volume `ain-data` as shown above.
- Or use compose: `docker compose up -d --build` (reads `AINS_PORT` and `AINS_AI_*` from `.env` — see `.env.example`).

## Run directly (without Docker)

```sh
cargo run --release          # http://localhost:6767  (AINS_PORT=xxxx to change)
cargo test --release
```

## Environment variables

| Variable                                         | Default                 | Notes                                                                                 |
| ------------------------------------------------ | ----------------------- | ------------------------------------------------------------------------------------- |
| `AINS_PORT` / `AINS_BIND`                        | `6767` / `0.0.0.0:6767` | Port / bind address inside the container                                              |
| `AINS_WEB`                                       | `web`                   | Static files folder                                                                   |
| `AINS_DATA`                                      | `data/ain.db`           | SQLite database file                                                                  |
| `AINS_AI_BASE` / `AINS_AI_KEY` / `AINS_AI_MODEL` | —                       | Server-side AI provider (optional — users can also configure it in the Settings page) |