use crate::models::{
    BankAccount, Counterparty, Currency, Invoice, InvoiceFilter, InvoiceItem, InvoiceStatus,
    InvoiceTemplate, InvoiceWithDetails, Profile,
};
use chrono::Datelike;
use rusqlite::{Connection, OptionalExtension, params, types::Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MIGRATION_0001: &str = include_str!("../migrations/0001_initial_schema.sql");
const MIGRATION_0002: &str = include_str!("../migrations/0002_templates_and_app_settings.sql");
const MIGRATION_0003: &str = include_str!("../migrations/0003_multiple_business_profiles.sql");
const MIGRATION_0004: &str = include_str!("../migrations/0004_counterparty_language.sql");
const MIGRATION_0005: &str = include_str!("../migrations/0005_template_language.sql");

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn default_db_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("com.invoice.generator").join("invoices.db")
    }

    pub fn open_default() -> Result<Self, String> {
        let db_path = Self::default_db_path();
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create DB directory {:?}: {}", parent, e))?;
        }
        let conn = Connection::open(&db_path)
            .map_err(|e| format!("Failed to open SQLite DB {:?}: {}", db_path, e))?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init()?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Failed to open in-memory SQLite DB: {}", e))?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> Result<(), String> {
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            let _ = conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;");
        }
        self.run_migrations()?;
        Ok(())
    }

    fn run_migrations(&self) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS __schema_migrations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                filename TEXT NOT NULL UNIQUE,
                executed_at INTEGER NOT NULL
            );",
        )
        .map_err(|e| format!("Failed to ensure __schema_migrations: {}", e))?;

        let mut applied = HashSet::new();
        {
            let mut stmt = conn
                .prepare("SELECT filename FROM __schema_migrations ORDER BY id ASC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for r in rows {
                if let Ok(name) = r {
                    applied.insert(name);
                }
            }
        }

        if let Ok(mut stmt) = conn.prepare("SELECT hash FROM __drizzle_migrations") {
            if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                for r in rows.flatten() {
                    applied.insert(r.trim_end_matches(".sql").to_string());
                    applied.insert(r);
                }
            }
        }

        let migrations = [
            ("0001_initial_schema.sql", MIGRATION_0001),
            ("0002_templates_and_app_settings.sql", MIGRATION_0002),
            ("0003_multiple_business_profiles.sql", MIGRATION_0003),
            ("0004_counterparty_language.sql", MIGRATION_0004),
            ("0005_template_language.sql", MIGRATION_0005),
        ];

        for (filename, sql) in migrations {
            let stem = filename.trim_end_matches(".sql");
            if applied.contains(filename) || applied.contains(stem) {
                continue;
            }

            let tx = conn.transaction().map_err(|e| e.to_string())?;
            for raw_stmt in sql.split("--> statement-breakpoint") {
                let stmt = raw_stmt.trim();
                if stmt.is_empty() {
                    continue;
                }
                if let Err(err) = tx.execute(stmt, []) {
                    let msg = err.to_string().to_lowercase();
                    if msg.contains("already exists") || msg.contains("duplicate column name") {
                        continue;
                    }
                    return Err(format!("Migration {} failed on `{}`: {}", filename, stmt, err));
                }
            }

            let now_ms = chrono::Utc::now().timestamp_millis();
            tx.execute(
                "INSERT INTO __schema_migrations (filename, executed_at) VALUES (?1, ?2)",
                params![filename, now_ms],
            )
            .map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())?;
        }

        Ok(())
    }

    // ----------------- Profiles -----------------
    fn map_profile_row(row: &rusqlite::Row) -> rusqlite::Result<Profile> {
        let currency_str: String = row.get(5)?;
        let is_def: i64 = row.get::<_, Option<i64>>(11)?.unwrap_or(0);
        Ok(Profile {
            id: row.get(0)?,
            profile_label: row.get(9)?,
            language: row.get(10)?,
            is_default: is_def != 0,
            business_name: row.get(1)?,
            tax_id: row.get(2)?,
            legal_address: row.get(3)?,
            email: row.get(4)?,
            default_currency: Currency::from_str_lossy(&currency_str),
            default_payment_terms: row.get(6)?,
            custom_typst_template: row.get(7)?,
            created_at: row.get(8)?,
        })
    }

    pub fn get_profiles(&self) -> Result<Vec<Profile>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, business_name, tax_id, legal_address, email, default_currency, default_payment_terms, custom_typst_template, created_at, profile_label, language, is_default
                 FROM profiles ORDER BY is_default DESC, id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], Self::map_profile_row)
            .map_err(|e| e.to_string())?;
        let mut list = Vec::new();
        for row in rows {
            list.push(row.map_err(|e| e.to_string())?);
        }
        Ok(list)
    }

    pub fn get_profile(&self) -> Result<Option<Profile>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, business_name, tax_id, legal_address, email, default_currency, default_payment_terms, custom_typst_template, created_at, profile_label, language, is_default
             FROM profiles ORDER BY is_default DESC, id ASC LIMIT 1",
            [],
            Self::map_profile_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn get_profile_by_id(&self, id: i64) -> Result<Option<Profile>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, business_name, tax_id, legal_address, email, default_currency, default_payment_terms, custom_typst_template, created_at, profile_label, language, is_default
             FROM profiles WHERE id = ?1",
            params![id],
            Self::map_profile_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn save_profile(&self, profile: &Profile) -> Result<i64, String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        let existing_count: i64 = tx
            .query_row("SELECT COUNT(*) FROM profiles", [], |row| row.get(0))
            .unwrap_or(0);
        let should_be_default = profile.is_default || existing_count == 0;

        if should_be_default {
            tx.execute("UPDATE profiles SET is_default = 0", [])
                .map_err(|e| e.to_string())?;
        }

        let label = profile
            .profile_label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let lang = profile
            .language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("EN");
        let email = profile.email.as_deref().filter(|s| !s.trim().is_empty());
        let terms = profile
            .default_payment_terms
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let tmpl = profile
            .custom_typst_template
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let is_def = if should_be_default { 1i64 } else { 0i64 };

        let id = if profile.id > 0 {
            tx.execute(
                "UPDATE profiles SET
                    profile_label = ?1,
                    language = ?2,
                    is_default = ?3,
                    business_name = ?4,
                    tax_id = ?5,
                    legal_address = ?6,
                    email = ?7,
                    default_currency = ?8,
                    default_payment_terms = ?9,
                    custom_typst_template = ?10
                 WHERE id = ?11",
                params![
                    label,
                    lang,
                    is_def,
                    profile.business_name,
                    profile.tax_id,
                    profile.legal_address,
                    email,
                    profile.default_currency.as_str(),
                    terms,
                    tmpl,
                    profile.id,
                ],
            )
            .map_err(|e| e.to_string())?;
            profile.id
        } else {
            tx.execute(
                "INSERT INTO profiles (profile_label, language, is_default, business_name, tax_id, legal_address, email, default_currency, default_payment_terms, custom_typst_template)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    label,
                    lang,
                    is_def,
                    profile.business_name,
                    profile.tax_id,
                    profile.legal_address,
                    email,
                    profile.default_currency.as_str(),
                    terms,
                    tmpl,
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.last_insert_rowid()
        };

        tx.commit().map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub fn set_default_profile(&self, id: i64) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("UPDATE profiles SET is_default = 0", [])
            .map_err(|e| e.to_string())?;
        tx.execute("UPDATE profiles SET is_default = 1 WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_profile(&self, id: i64) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let linked: Option<i64> = conn
            .query_row(
                "SELECT id FROM invoices WHERE profile_id = ?1 LIMIT 1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if linked.is_some() {
            return Err(
                "Cannot delete business profile because it is associated with existing invoices."
                    .to_string(),
            );
        }

        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM profiles WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;

        let has_default: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM profiles WHERE is_default = 1",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if has_default == 0 {
            tx.execute(
                "UPDATE profiles SET is_default = 1 WHERE id = (SELECT id FROM profiles ORDER BY id ASC LIMIT 1)",
                [],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn ensure_profile_id(&self) -> Result<i64, String> {
        if let Some(p) = self.get_profile()? {
            return Ok(p.id);
        }
        self.save_profile(&Profile {
            is_default: true,
            ..Default::default()
        })
    }

    // ----------------- Bank Accounts -----------------
    pub fn get_bank_accounts(&self) -> Result<Vec<BankAccount>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, profile_id, account_label, beneficiary_name, bank_name, bank_address, iban, swift_bic, intermediary_bank_name, intermediary_swift, is_default
                 FROM bank_accounts ORDER BY is_default DESC, id DESC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                let is_def: i64 = row.get::<_, Option<i64>>(10)?.unwrap_or(0);
                Ok(BankAccount {
                    id: row.get(0)?,
                    profile_id: row.get(1)?,
                    account_label: row.get(2)?,
                    beneficiary_name: row.get(3)?,
                    bank_name: row.get(4)?,
                    bank_address: row.get(5)?,
                    iban: row.get(6)?,
                    swift_bic: row.get(7)?,
                    intermediary_bank_name: row.get(8)?,
                    intermediary_swift: row.get(9)?,
                    is_default: is_def != 0,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut list = Vec::new();
        for row in rows {
            list.push(row.map_err(|e| e.to_string())?);
        }
        Ok(list)
    }

    pub fn save_bank_account(&self, account: &BankAccount) -> Result<i64, String> {
        let profile_id = self.ensure_profile_id()?;
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        if account.is_default {
            tx.execute("UPDATE bank_accounts SET is_default = 0", [])
                .map_err(|e| e.to_string())?;
        }

        let bank_addr = account.bank_address.as_deref().filter(|s| !s.trim().is_empty());
        let inter_bank = account
            .intermediary_bank_name
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let inter_swift = account
            .intermediary_swift
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let is_def = if account.is_default { 1i64 } else { 0i64 };

        let id = if account.id > 0 {
            tx.execute(
                "UPDATE bank_accounts SET
                    account_label = ?1,
                    beneficiary_name = ?2,
                    bank_name = ?3,
                    bank_address = ?4,
                    iban = ?5,
                    swift_bic = ?6,
                    intermediary_bank_name = ?7,
                    intermediary_swift = ?8,
                    is_default = ?9
                 WHERE id = ?10",
                params![
                    account.account_label,
                    account.beneficiary_name,
                    account.bank_name,
                    bank_addr,
                    account.iban,
                    account.swift_bic,
                    inter_bank,
                    inter_swift,
                    is_def,
                    account.id,
                ],
            )
            .map_err(|e| e.to_string())?;
            account.id
        } else {
            tx.execute(
                "INSERT INTO bank_accounts (profile_id, account_label, beneficiary_name, bank_name, bank_address, iban, swift_bic, intermediary_bank_name, intermediary_swift, is_default)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    profile_id,
                    account.account_label,
                    account.beneficiary_name,
                    account.bank_name,
                    bank_addr,
                    account.iban,
                    account.swift_bic,
                    inter_bank,
                    inter_swift,
                    is_def,
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.last_insert_rowid()
        };

        tx.commit().map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub fn delete_bank_account(&self, id: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let linked: Option<i64> = conn
            .query_row(
                "SELECT id FROM invoices WHERE bank_account_id = ?1 LIMIT 1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if linked.is_some() {
            return Err(
                "Cannot delete bank account because it is associated with existing invoices."
                    .to_string(),
            );
        }

        conn.execute("DELETE FROM bank_accounts WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ----------------- Counterparties -----------------
    pub fn get_counterparties(&self) -> Result<Vec<Counterparty>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, business_name, tax_id, director_name, legal_address, actual_address, email, created_at, language
                 FROM counterparties ORDER BY business_name ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                Ok(Counterparty {
                    id: row.get(0)?,
                    language: row.get(8)?,
                    business_name: row.get(1)?,
                    tax_id: row.get(2)?,
                    director_name: row.get(3)?,
                    legal_address: row.get(4)?,
                    actual_address: row.get(5)?,
                    email: row.get(6)?,
                    created_at: row.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut list = Vec::new();
        for row in rows {
            list.push(row.map_err(|e| e.to_string())?);
        }
        Ok(list)
    }

    pub fn save_counterparty(&self, counterparty: &Counterparty) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let director = counterparty
            .director_name
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let actual_addr = counterparty
            .actual_address
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let email = counterparty
            .email
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let lang = counterparty
            .language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_uppercase)
            .unwrap_or_else(|| "EN".to_string());

        if counterparty.id > 0 {
            conn.execute(
                "UPDATE counterparties SET
                    business_name = ?1,
                    tax_id = ?2,
                    director_name = ?3,
                    legal_address = ?4,
                    actual_address = ?5,
                    email = ?6,
                    language = ?7
                 WHERE id = ?8",
                params![
                    counterparty.business_name,
                    counterparty.tax_id,
                    director,
                    counterparty.legal_address,
                    actual_addr,
                    email,
                    lang,
                    counterparty.id,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(counterparty.id)
        } else {
            conn.execute(
                "INSERT INTO counterparties (business_name, tax_id, director_name, legal_address, actual_address, email, language)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    counterparty.business_name,
                    counterparty.tax_id,
                    director,
                    counterparty.legal_address,
                    actual_addr,
                    email,
                    lang,
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(conn.last_insert_rowid())
        }
    }

    pub fn delete_counterparty(&self, id: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let linked: Option<i64> = conn
            .query_row(
                "SELECT id FROM invoices WHERE counterparty_id = ?1 LIMIT 1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if linked.is_some() {
            return Err(
                "Cannot delete counterparty because it is associated with existing invoices."
                    .to_string(),
            );
        }

        conn.execute("DELETE FROM counterparties WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ----------------- Invoices & Items -----------------
    pub fn get_next_invoice_number(&self, issue_date: Option<&str>) -> Result<String, String> {
        let (year, month) = if let Some(date_str) = issue_date {
            if let Ok(parsed) = chrono::NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d") {
                (parsed.year(), parsed.month())
            } else {
                let now = chrono::Local::now().date_naive();
                (now.year(), now.month())
            }
        } else {
            let now = chrono::Local::now().date_naive();
            (now.year(), now.month())
        };

        let prefix = format!("INV-{:04}{:02}-", year, month);
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT invoice_number FROM invoices ORDER BY id DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;

        let mut max_seq: u32 = 0;
        for row in rows {
            if let Ok(inv_num) = row {
                if let Some(rest) = inv_num.strip_prefix(&prefix) {
                    if let Ok(seq) = rest.parse::<u32>() {
                        if seq > max_seq {
                            max_seq = seq;
                        }
                    }
                }
            }
        }

        Ok(format!("{}{:02}", prefix, max_seq + 1))
    }

    pub fn get_invoices(&self, filter: &InvoiceFilter) -> Result<Vec<InvoiceWithDetails>, String> {
        let profiles = self.get_profiles()?;
        let default_profile = profiles
            .iter()
            .find(|p| p.is_default)
            .or_else(|| profiles.first())
            .cloned();
        let profile_map: HashMap<i64, Profile> =
            profiles.into_iter().map(|p| (p.id, p)).collect();

        let counterparties = self.get_counterparties()?;
        let bank_accounts = self.get_bank_accounts()?;
        let cp_map: HashMap<i64, Counterparty> =
            counterparties.into_iter().map(|c| (c.id, c)).collect();
        let ba_map: HashMap<i64, BankAccount> =
            bank_accounts.into_iter().map(|b| (b.id, b)).collect();

        let conn = self.conn.lock().map_err(|e| e.to_string())?;

        let mut query = String::from(
            "SELECT id, invoice_number, issue_date, due_date, paid_date, counterparty_id, bank_account_id, currency, total_amount, amount_in_words, notes, status, template_id, template_markup, created_at, profile_id
             FROM invoices",
        );
        let mut conditions: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();

        if let Some(start) = filter.start_date.as_deref().filter(|s| !s.trim().is_empty()) {
            values.push(Value::Text(start.trim().to_string()));
            conditions.push(format!("issue_date >= ?{}", values.len()));
        }
        if let Some(end) = filter.end_date.as_deref().filter(|s| !s.trim().is_empty()) {
            values.push(Value::Text(end.trim().to_string()));
            conditions.push(format!("issue_date <= ?{}", values.len()));
        }
        if let Some(cp_id) = filter.counterparty_id.filter(|id| *id > 0) {
            values.push(Value::Integer(cp_id));
            conditions.push(format!("counterparty_id = ?{}", values.len()));
        }
        if let Some(status) = filter.status {
            values.push(Value::Text(status.as_str().to_string()));
            conditions.push(format!("status = ?{}", values.len()));
        }

        if !conditions.is_empty() {
            query.push_str(" WHERE ");
            query.push_str(&conditions.join(" AND "));
        }
        query.push_str(" ORDER BY id DESC");

        let mut inv_stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
        let param_refs: Vec<&dyn rusqlite::ToSql> =
            values.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
        let inv_rows = inv_stmt
            .query_map(param_refs.as_slice(), |row| {
                let currency_str: String = row.get(7)?;
                let status_str: Option<String> = row.get(11)?;
                Ok(Invoice {
                    id: Some(row.get(0)?),
                    invoice_number: row.get(1)?,
                    issue_date: row.get(2)?,
                    due_date: row.get(3)?,
                    paid_date: row.get(4)?,
                    profile_id: row.get(15)?,
                    counterparty_id: row.get(5)?,
                    bank_account_id: row.get(6)?,
                    currency: Currency::from_str_lossy(&currency_str),
                    total_amount: row.get(8)?,
                    amount_in_words: row.get(9)?,
                    notes: row.get(10)?,
                    status: InvoiceStatus::from_str_lossy(
                        status_str.as_deref().unwrap_or("DRAFT"),
                    ),
                    template_id: row.get(12)?,
                    template_markup: row.get(13)?,
                    created_at: row.get(14)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut invoices = Vec::new();
        for row in inv_rows {
            invoices.push(row.map_err(|e| e.to_string())?);
        }

        if invoices.is_empty() {
            return Ok(Vec::new());
        }

        let mut items_stmt = conn
            .prepare(
                "SELECT id, invoice_id, item_order, description, unit, unit_price, quantity, amount
                 FROM invoice_items ORDER BY item_order ASC",
            )
            .map_err(|e| e.to_string())?;
        let item_rows = items_stmt
            .query_map([], |row| {
                Ok(InvoiceItem {
                    id: Some(row.get(0)?),
                    invoice_id: Some(row.get(1)?),
                    item_order: row.get(2)?,
                    description: row.get(3)?,
                    unit: row.get(4)?,
                    unit_price: row.get(5)?,
                    quantity: row.get(6)?,
                    amount: row.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut items_by_invoice: HashMap<i64, Vec<InvoiceItem>> = HashMap::new();
        for row in item_rows {
            let item = row.map_err(|e| e.to_string())?;
            if let Some(inv_id) = item.invoice_id {
                items_by_invoice.entry(inv_id).or_default().push(item);
            }
        }

        Ok(invoices
            .into_iter()
            .map(|inv| {
                let id = inv.id.unwrap_or(0);
                let profile = inv
                    .profile_id
                    .and_then(|pid| profile_map.get(&pid).cloned())
                    .or_else(|| default_profile.clone());
                let counterparty = cp_map.get(&inv.counterparty_id).cloned();
                let bank_account = ba_map.get(&inv.bank_account_id).cloned();
                let items = items_by_invoice.remove(&id).unwrap_or_default();
                InvoiceWithDetails {
                    invoice: inv,
                    profile,
                    counterparty,
                    bank_account,
                    items,
                }
            })
            .collect())
    }

    pub fn save_invoice(&self, invoice: &Invoice, items: &[InvoiceItem]) -> Result<i64, String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        let due_date = invoice.due_date.as_deref().filter(|s| !s.trim().is_empty());
        let paid_date = invoice
            .paid_date
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let notes = invoice.notes.as_deref().filter(|s| !s.trim().is_empty());
        let template_id = invoice
            .template_id
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let template_markup = invoice
            .template_markup
            .as_deref()
            .filter(|s| !s.trim().is_empty());

        let invoice_id = if let Some(id) = invoice.id.filter(|id| *id > 0) {
            tx.execute(
                "UPDATE invoices SET
                    invoice_number = ?1,
                    issue_date = ?2,
                    due_date = ?3,
                    paid_date = ?4,
                    counterparty_id = ?5,
                    bank_account_id = ?6,
                    currency = ?7,
                    total_amount = ?8,
                    amount_in_words = ?9,
                    notes = ?10,
                    status = ?11,
                    template_id = ?12,
                    template_markup = ?13,
                    profile_id = ?14
                 WHERE id = ?15",
                params![
                    invoice.invoice_number,
                    invoice.issue_date,
                    due_date,
                    paid_date,
                    invoice.counterparty_id,
                    invoice.bank_account_id,
                    invoice.currency.as_str(),
                    invoice.total_amount,
                    invoice.amount_in_words,
                    notes,
                    invoice.status.as_str(),
                    template_id,
                    template_markup,
                    invoice.profile_id,
                    id,
                ],
            )
            .map_err(|e| e.to_string())?;
            id
        } else {
            tx.execute(
                "INSERT INTO invoices (invoice_number, issue_date, due_date, paid_date, counterparty_id, bank_account_id, currency, total_amount, amount_in_words, notes, status, template_id, template_markup, profile_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    invoice.invoice_number,
                    invoice.issue_date,
                    due_date,
                    paid_date,
                    invoice.counterparty_id,
                    invoice.bank_account_id,
                    invoice.currency.as_str(),
                    invoice.total_amount,
                    invoice.amount_in_words,
                    notes,
                    invoice.status.as_str(),
                    template_id,
                    template_markup,
                    invoice.profile_id,
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.last_insert_rowid()
        };

        tx.execute(
            "DELETE FROM invoice_items WHERE invoice_id = ?1",
            params![invoice_id],
        )
        .map_err(|e| e.to_string())?;

        for (idx, item) in items.iter().enumerate() {
            let unit = if item.unit.trim().is_empty() {
                "unit"
            } else {
                item.unit.as_str()
            };
            tx.execute(
                "INSERT INTO invoice_items (invoice_id, item_order, description, unit, unit_price, quantity, amount)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    invoice_id,
                    (idx + 1) as i64,
                    item.description,
                    unit,
                    item.unit_price,
                    item.quantity,
                    item.amount,
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        tx.commit().map_err(|e| e.to_string())?;
        Ok(invoice_id)
    }

    pub fn delete_invoice(&self, id: i64) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM invoice_items WHERE invoice_id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM invoices WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_invoice_status(
        &self,
        id: i64,
        status: InvoiceStatus,
        paid_date: Option<&str>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let final_paid_date = match status {
            InvoiceStatus::Paid => Some(
                paid_date
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&today)
                    .to_string(),
            ),
            InvoiceStatus::Draft => None,
        };
        conn.execute(
            "UPDATE invoices SET status = ?1, paid_date = ?2 WHERE id = ?3",
            params![status.as_str(), final_paid_date, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ----------------- Custom Templates -----------------
    pub fn get_custom_templates(&self) -> Result<Vec<InvoiceTemplate>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, description, badge, accent_color, typst_markup, language
                 FROM custom_templates ORDER BY rowid ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                Ok(InvoiceTemplate {
                    id: row.get(0)?,
                    language: row.get(6)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    badge: row.get(3)?,
                    accent_color: row.get(4)?,
                    typst_markup: row.get(5)?,
                    is_builtin: false,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut list = Vec::new();
        for row in rows {
            list.push(row.map_err(|e| e.to_string())?);
        }
        Ok(list)
    }

    pub fn save_custom_template(&self, template: &InvoiceTemplate) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = chrono::Utc::now().to_rfc3339();
        let lang = template
            .language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_uppercase)
            .unwrap_or_else(|| "EN".to_string());
        conn.execute(
            "INSERT INTO custom_templates (id, name, description, badge, accent_color, typst_markup, created_at, language)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                badge = excluded.badge,
                accent_color = excluded.accent_color,
                typst_markup = excluded.typst_markup,
                language = excluded.language",
            params![
                template.id,
                template.name,
                template.description,
                template.badge,
                template.accent_color,
                template.typst_markup,
                now,
                lang,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_all_language_codes(&self) -> Vec<String> {
        let mut codes = std::collections::BTreeSet::new();
        codes.insert("EN".to_string());
        if let Ok(conn) = self.conn.lock() {
            for sql in [
                "SELECT DISTINCT language FROM profiles WHERE language IS NOT NULL",
                "SELECT DISTINCT language FROM counterparties WHERE language IS NOT NULL",
                "SELECT DISTINCT language FROM custom_templates WHERE language IS NOT NULL",
            ] {
                if let Ok(mut stmt) = conn.prepare(sql) {
                    if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                        for code in rows.flatten() {
                            let clean = code.trim().to_uppercase();
                            if !clean.is_empty() {
                                codes.insert(clean);
                            }
                        }
                    }
                }
            }
        }
        codes.into_iter().collect()
    }

    pub fn delete_custom_template(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM custom_templates WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ----------------- App Settings -----------------
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM app_settings WHERE key = ?1", params![key])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::builtin_templates;

    #[test]
    fn migrations_and_crud_work_with_per_invoice_template() {
        let db = Db::open_in_memory().expect("open in-memory db");
        // Calling run_migrations again must be idempotent
        db.run_migrations().expect("idempotent migrations");

        let profile = Profile {
            profile_label: Some("Main (English)".to_string()),
            language: Some("EN".to_string()),
            is_default: true,
            business_name: "Teknos LLC".to_string(),
            tax_id: "123456789".to_string(),
            legal_address: "42 Rustaveli Ave, Tbilisi".to_string(),
            email: Some("billing@teknos.ge".to_string()),
            default_currency: Currency::USD,
            default_payment_terms: Some("Net 14".to_string()),
            ..Default::default()
        };
        let en_profile_id = db.save_profile(&profile).expect("save en profile");
        let loaded_profile = db.get_profile().unwrap().unwrap();
        assert_eq!(loaded_profile.id, en_profile_id);
        assert_eq!(loaded_profile.business_name, "Teknos LLC");
        assert!(loaded_profile.is_default);

        // Save a second localized profile (Georgian)
        let ka_profile_id = db
            .save_profile(&Profile {
                profile_label: Some("Main (Georgian)".to_string()),
                language: Some("KA".to_string()),
                is_default: false,
                business_name: "შპს ტექნოს".to_string(),
                tax_id: "123456789".to_string(),
                legal_address: "რუსთაველის გამზ. 42, თბილისი".to_string(),
                default_currency: Currency::GEL,
                ..Default::default()
            })
            .expect("save ka profile");
        assert_eq!(db.get_profiles().unwrap().len(), 2);

        let bank_id = db
            .save_bank_account(&BankAccount {
                id: 0,
                profile_id: loaded_profile.id,
                account_label: "BOG USD".to_string(),
                beneficiary_name: "Teknos LLC".to_string(),
                bank_name: "Bank of Georgia".to_string(),
                bank_address: None,
                iban: "GE29BG0000000123456789".to_string(),
                swift_bic: "BAGAGE22".to_string(),
                intermediary_bank_name: None,
                intermediary_swift: None,
                is_default: true,
            })
            .expect("save bank");

        let cp_id = db
            .save_counterparty(&Counterparty {
                id: 0,
                language: Some("KA".to_string()),
                business_name: "Acme Corp".to_string(),
                tax_id: "987654321".to_string(),
                director_name: Some("Jane Doe".to_string()),
                legal_address: "100 Main St".to_string(),
                actual_address: None,
                email: None,
                created_at: None,
            })
            .expect("save counterparty");

        let tmpl = builtin_templates().into_iter().nth(2).unwrap();
        let inv_id = db
            .save_invoice(
                &Invoice {
                    id: None,
                    invoice_number: "INV-202612-01".to_string(),
                    issue_date: "2026-12-15".to_string(),
                    due_date: Some("2026-12-30".to_string()),
                    paid_date: None,
                    profile_id: Some(ka_profile_id),
                    counterparty_id: cp_id,
                    bank_account_id: bank_id,
                    currency: Currency::USD,
                    total_amount: 1500.0,
                    amount_in_words: "One thousand five hundred USD".to_string(),
                    notes: Some("Thanks".to_string()),
                    status: InvoiceStatus::Draft,
                    template_id: Some(tmpl.id.clone()),
                    template_markup: Some(tmpl.typst_markup.clone()),
                    created_at: None,
                },
                &[InvoiceItem {
                    id: None,
                    invoice_id: None,
                    item_order: 1,
                    description: "Rust GPUI Migration".to_string(),
                    unit: "Services".to_string(),
                    unit_price: 1500.0,
                    quantity: 1.0,
                    amount: 1500.0,
                }],
            )
            .expect("save invoice");

        assert!(db.delete_counterparty(cp_id).is_err());
        assert!(db.delete_bank_account(bank_id).is_err());
        assert!(db.delete_profile(ka_profile_id).is_err());

        let next_num = db.get_next_invoice_number(Some("2026-12-15")).unwrap();
        assert_eq!(next_num, "INV-202612-02");

        let invoices = db.get_invoices(&InvoiceFilter::default()).unwrap();
        assert_eq!(invoices.len(), 1);
        assert_eq!(invoices[0].invoice.id, Some(inv_id));
        assert_eq!(invoices[0].invoice.profile_id, Some(ka_profile_id));
        assert_eq!(
            invoices[0].profile.as_ref().map(|p| p.business_name.as_str()),
            Some("შპს ტექნოს")
        );
        assert_eq!(
            invoices[0].profile.as_ref().and_then(|p| p.language.as_deref()),
            Some("KA")
        );
        assert_eq!(
            invoices[0].counterparty.as_ref().map(|c| c.language_code()).as_deref(),
            Some("KA")
        );
        assert_eq!(
            invoices[0].invoice.template_id.as_deref(),
            Some("executive_indigo")
        );
        assert_eq!(invoices[0].items.len(), 1);

        // Switching default profile works
        db.set_default_profile(ka_profile_id).unwrap();
        assert_eq!(db.get_profile().unwrap().unwrap().id, ka_profile_id);
        // Deleting unlinked profile succeeds
        db.delete_profile(en_profile_id).unwrap();
        assert_eq!(db.get_profiles().unwrap().len(), 1);

        db.update_invoice_status(inv_id, InvoiceStatus::Paid, Some("2026-12-16"))
            .unwrap();
        let paid_invoices = db
            .get_invoices(&InvoiceFilter {
                status: Some(InvoiceStatus::Paid),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(paid_invoices.len(), 1);
        assert_eq!(paid_invoices[0].invoice.paid_date.as_deref(), Some("2026-12-16"));

        db.save_custom_template(&InvoiceTemplate {
            id: "custom_1".to_string(),
            language: Some("DE".to_string()),
            name: "My Custom".to_string(),
            description: "Custom test".to_string(),
            badge: "Custom".to_string(),
            accent_color: "#3b82f6".to_string(),
            typst_markup: "#text[Hello]".to_string(),
            is_builtin: false,
        })
        .unwrap();
        let saved_tmpls = db.get_custom_templates().unwrap();
        assert_eq!(saved_tmpls.len(), 1);
        assert_eq!(saved_tmpls[0].language_code(), "DE");

        let all_langs = db.get_all_language_codes();
        assert!(all_langs.contains(&"DE".to_string()));
        assert!(all_langs.contains(&"EN".to_string()));
        assert!(all_langs.contains(&"KA".to_string()));

        db.delete_custom_template("custom_1").unwrap();
        assert_eq!(db.get_custom_templates().unwrap().len(), 0);

        db.set_setting("theme", "light").unwrap();
        assert_eq!(db.get_setting("theme").unwrap().as_deref(), Some("light"));

        let default_path = Db::default_db_path();
        assert!(
            default_path.ends_with("com.invoice.generator/invoices.db"),
            "Unexpected default DB path: {:?}",
            default_path
        );
        #[cfg(target_os = "macos")]
        assert!(
            default_path
                .to_string_lossy()
                .contains("Library/Application Support/com.invoice.generator/invoices.db"),
            "Expected macOS Application Support DB path, got: {:?}",
            default_path
        );
    }
}
