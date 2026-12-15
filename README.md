# Invoice Generator

A native desktop application for creating, managing, and exporting professional invoices. Built with **Rust**, **GPUI (`gpui-kit`)**, **SQLite (`rusqlite`)**, and **Typst CLI**.

---

## Features

- **Native GPU-Accelerated UI**: Built directly in Rust with Zed's **GPUI** framework and `gpui-kit` components (zero Node.js / browser webview overhead), supporting dark & light themes.
- **Local On-Device Storage**: All business profiles, bank accounts, counterparties, invoices, custom templates, and app preferences are stored locally in SQLite (`invoices.db`) at your OS config directory (compatible with existing `com.invoice.generator` databases).
- **Per-Invoice Template Selection & Live Typst Preview**:
  - 4 built-in presets (*Standard Professional*, *Modern Emerald*, *Executive Indigo*, *Formal Corporate*) plus user-created custom templates.
  - Switch templates per invoice directly inside the **Invoice Builder** with instant live Typst PNG preview and per-invoice persistence (`template_id` / `template_markup`).
  - Full **Templates & Designs Library** for creating, duplicating, editing, and previewing custom Typst layouts.
- **Native Save Dialog with Custom Filenames**:
  - Export from **Invoice Builder** or **Invoices Ledger** using the native Save dialog (`Invoice_<number>.pdf` suggested by default), honoring any custom directory and custom filename you enter (including filenames containing dots).
- **Automatic Invoice Numbering & Status Tracking**:
  - Configurable monthly sequence (`INV-YYYYMM-XX`).
  - Invoice status transitions (`DRAFT` $\leftrightarrow$ `PAID`) with payment date recording.
- **Amount-in-Words Engine**: Spells out numeric totals in formal English (e.g. `1400.00 GEL` $\rightarrow$ `"One thousand four hundred GEL"`).
- **Multi-Bank Account, Multi-Profile & Counterparty Directories**: Store multiple seller business profiles (including localized versions in different languages such as `EN`, `KA`, `DE`), bank accounts (IBAN, SWIFT/BIC, Intermediary Bank), and client counterparties with deletion safeguards, and choose the seller profile per invoice.
- **Google Drive Backup & Sheet Export**:
  - OAuth2 PKCE authentication flow using `https://www.googleapis.com/auth/drive.file`.
  - PDF upload to your Google Drive folder and CSV ledger summary export to Google Sheets.
- **Automated SQL Migrations**: Migrations in `migrations/` (`0001_initial_schema.sql`, `0002_templates_and_app_settings.sql`) are embedded in the binary and run automatically on launch.

---

## Tech Stack

| Component | Technology | Purpose |
| --- | --- | --- |
| **Desktop Framework** | [GPUI](https://www.gpui.rs) via [`gpui-kit`](https://gpui-kit.com) | GPU-accelerated native Rust UI & windowing |
| **Language** | Rust (Edition 2024) | Single-binary desktop application |
| **Database** | SQLite via `rusqlite` (`bundled`) | Local relational database & automated migrations |
| **PDF & Preview Renderer** | [Typst CLI](https://typst.app) | Fast markup compilation to PDF and live PNG page previews |
| **Cloud Sync** | `reqwest` + `tiny_http` + `tokio` | Google OAuth2 PKCE & Google Drive v3 API |

---

## Prerequisites & Local Setup

### 1. Prerequisites
- **Rust**: `rustc` & `cargo` (toolchain pinned via `rust-toolchain.toml`)
- **Typst CLI**: `typst` binary installed (`brew install typst`, `cargo install typst-cli`, or placed in `bin/typst`)

### 2. Environment Configuration (Optional, for Google Drive OAuth)
Create a `.env` file in the root directory (copy from `.env.example`):

```bash
VITE_GOOGLE_CLIENT_ID=your_google_client_id_here
VITE_GOOGLE_CLIENT_SECRET=your_google_client_secret_here
```

### 3. Running & Testing Locally

```bash
# Run unit tests
cargo test

# Run the desktop app
cargo run

# Build optimized release binary
cargo build --release
```

---

## Database & Migrations

Database tables are defined in:
- [`migrations/0001_initial_schema.sql`](file:///Users/levshitsvv/Projects/Sandbox/invoice-generator/migrations/0001_initial_schema.sql)
- [`migrations/0002_templates_and_app_settings.sql`](file:///Users/levshitsvv/Projects/Sandbox/invoice-generator/migrations/0002_templates_and_app_settings.sql)
- [`migrations/0003_multiple_business_profiles.sql`](file:///Users/levshitsvv/Projects/Sandbox/invoice-generator/migrations/0003_multiple_business_profiles.sql)

On macOS, the database is stored at `~/Library/Application Support/com.invoice.generator/invoices.db`.

---

## License

Distributed under the MIT License.
