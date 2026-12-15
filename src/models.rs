use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Currency {
    GEL,
    EUR,
    USD,
    GBP,
}

impl Currency {
    pub fn all() -> &'static [Currency] {
        &[Currency::GEL, Currency::EUR, Currency::USD, Currency::GBP]
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Currency::GEL => "GEL",
            Currency::EUR => "EUR",
            Currency::USD => "USD",
            Currency::GBP => "GBP",
        }
    }

    pub fn symbol(&self) -> &'static str {
        match self {
            Currency::GEL => "GEL ",
            Currency::EUR => "€",
            Currency::USD => "$",
            Currency::GBP => "£",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Currency::GEL => "GEL (Georgian Lari)",
            Currency::EUR => "EUR (Euro €)",
            Currency::USD => "USD (US Dollar $)",
            Currency::GBP => "GBP (British Pound £)",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "EUR" => Currency::EUR,
            "USD" => Currency::USD,
            "GBP" => Currency::GBP,
            _ => Currency::GEL,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvoiceStatus {
    Draft,
    Paid,
}

impl InvoiceStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            InvoiceStatus::Draft => "DRAFT",
            InvoiceStatus::Paid => "PAID",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "PAID" => InvoiceStatus::Paid,
            _ => InvoiceStatus::Draft,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: i64,
    pub profile_label: Option<String>,
    pub language: Option<String>,
    pub is_default: bool,
    pub business_name: String,
    pub tax_id: String,
    pub legal_address: String,
    pub email: Option<String>,
    pub default_currency: Currency,
    pub default_payment_terms: Option<String>,
    pub custom_typst_template: Option<String>,
    pub created_at: Option<String>,
}

impl Profile {
    pub fn display_label(&self) -> String {
        if let Some(lbl) = self.profile_label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return lbl.to_string();
        }
        if !self.business_name.trim().is_empty() {
            return self.business_name.trim().to_string();
        }
        "Business Profile".to_string()
    }

    pub fn language_code(&self) -> String {
        self.language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("EN")
            .to_uppercase()
    }
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: 0,
            profile_label: None,
            language: Some("EN".to_string()),
            is_default: false,
            business_name: String::new(),
            tax_id: String::new(),
            legal_address: String::new(),
            email: None,
            default_currency: Currency::GEL,
            default_payment_terms: None,
            custom_typst_template: None,
            created_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankAccount {
    pub id: i64,
    pub profile_id: i64,
    pub account_label: String,
    pub beneficiary_name: String,
    pub bank_name: String,
    pub bank_address: Option<String>,
    pub iban: String,
    pub swift_bic: String,
    pub intermediary_bank_name: Option<String>,
    pub intermediary_swift: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Counterparty {
    pub id: i64,
    pub language: Option<String>,
    pub business_name: String,
    pub tax_id: String,
    pub director_name: Option<String>,
    pub legal_address: String,
    pub actual_address: Option<String>,
    pub email: Option<String>,
    pub created_at: Option<String>,
}

impl Counterparty {
    pub fn language_code(&self) -> String {
        self.language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("EN")
            .to_uppercase()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceItem {
    pub id: Option<i64>,
    pub invoice_id: Option<i64>,
    pub item_order: i64,
    pub description: String,
    pub unit: String,
    pub unit_price: f64,
    pub quantity: f64,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invoice {
    pub id: Option<i64>,
    pub invoice_number: String,
    pub issue_date: String,
    pub due_date: Option<String>,
    pub paid_date: Option<String>,
    pub profile_id: Option<i64>,
    pub counterparty_id: i64,
    pub bank_account_id: i64,
    pub currency: Currency,
    pub total_amount: f64,
    pub amount_in_words: String,
    pub notes: Option<String>,
    pub status: InvoiceStatus,
    pub template_id: Option<String>,
    pub template_markup: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceWithDetails {
    pub invoice: Invoice,
    pub profile: Option<Profile>,
    pub counterparty: Option<Counterparty>,
    pub bank_account: Option<BankAccount>,
    pub items: Vec<InvoiceItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvoiceTemplate {
    pub id: String,
    pub language: Option<String>,
    pub name: String,
    pub description: String,
    pub badge: String,
    pub accent_color: String,
    pub typst_markup: String,
    pub is_builtin: bool,
}

impl InvoiceTemplate {
    pub fn language_code(&self) -> String {
        self.language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("EN")
            .to_uppercase()
    }
}

#[derive(Debug, Clone, Default)]
pub struct InvoiceFilter {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub counterparty_id: Option<i64>,
    pub status: Option<InvoiceStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceItemPayload {
    pub description: String,
    pub unit: String,
    pub unit_price: f64,
    pub quantity: f64,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoicePayload {
    pub invoice_number: String,
    pub issue_date: String,
    pub due_date: Option<String>,
    pub seller_name: String,
    pub seller_tax_id: String,
    pub seller_address: String,
    pub seller_language: Option<String>,
    pub buyer_name: String,
    pub buyer_tax_id: String,
    pub buyer_director: Option<String>,
    pub buyer_address: String,
    pub buyer_language: Option<String>,
    pub bank_account_label: String,
    pub bank_beneficiary: String,
    pub bank_name: String,
    pub bank_address: Option<String>,
    pub bank_iban: String,
    pub bank_swift: String,
    pub intermediary_bank: Option<String>,
    pub intermediary_swift: Option<String>,
    pub currency: String,
    pub total_amount: f64,
    pub amount_in_words: String,
    pub notes: Option<String>,
    pub custom_typst_template: Option<String>,
    pub items: Vec<InvoiceItemPayload>,
}

impl InvoicePayload {
    pub fn from_invoice(
        details: &InvoiceWithDetails,
        profile: Option<&Profile>,
        resolved_template_markup: Option<String>,
    ) -> Self {
        let seller_name = profile
            .map(|p| p.business_name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Your Business Name".to_string());
        let seller_tax_id = profile
            .map(|p| p.tax_id.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "123456789".to_string());
        let seller_address = profile
            .map(|p| p.legal_address.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Address".to_string());

        let seller_language = profile.and_then(|p| p.language.clone());

        let cp = details.counterparty.as_ref();
        let ba = details.bank_account.as_ref();

        Self {
            invoice_number: details.invoice.invoice_number.clone(),
            issue_date: details.invoice.issue_date.clone(),
            due_date: details.invoice.due_date.clone(),
            seller_name,
            seller_tax_id,
            seller_address,
            seller_language,
            buyer_name: cp.map(|c| c.business_name.clone()).unwrap_or_else(|| "Buyer".to_string()),
            buyer_tax_id: cp.map(|c| c.tax_id.clone()).unwrap_or_default(),
            buyer_director: cp.and_then(|c| c.director_name.clone()),
            buyer_address: cp.map(|c| c.legal_address.clone()).unwrap_or_default(),
            buyer_language: cp.and_then(|c| c.language.clone()),
            bank_account_label: ba
                .map(|b| b.account_label.clone())
                .unwrap_or_else(|| "Bank Account".to_string()),
            bank_beneficiary: ba.map(|b| b.beneficiary_name.clone()).unwrap_or_default(),
            bank_name: ba.map(|b| b.bank_name.clone()).unwrap_or_default(),
            bank_address: ba.and_then(|b| b.bank_address.clone()),
            bank_iban: ba.map(|b| b.iban.clone()).unwrap_or_default(),
            bank_swift: ba.map(|b| b.swift_bic.clone()).unwrap_or_default(),
            intermediary_bank: ba.and_then(|b| b.intermediary_bank_name.clone()),
            intermediary_swift: ba.and_then(|b| b.intermediary_swift.clone()),
            currency: details.invoice.currency.as_str().to_string(),
            total_amount: details.invoice.total_amount,
            amount_in_words: details.invoice.amount_in_words.clone(),
            notes: details.invoice.notes.clone(),
            custom_typst_template: resolved_template_markup,
            items: details
                .items
                .iter()
                .map(|it| InvoiceItemPayload {
                    description: it.description.clone(),
                    unit: it.unit.clone(),
                    unit_price: it.unit_price,
                    quantity: it.quantity,
                    amount: it.amount,
                })
                .collect(),
        }
    }
}
