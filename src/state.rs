use crate::db::Db;
use crate::drive;
use crate::models::{InvoicePayload, InvoiceWithDetails};
use crate::templates;
use crate::typst;
use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveView {
    Ledger,
    Builder,
    Counterparties,
    Templates,
    Settings,
}

#[derive(Clone)]
pub struct AppShared {
    pub db: Db,
    pub rt: Arc<tokio::runtime::Runtime>,
    pub is_auto_syncing: Arc<AtomicBool>,
}

impl AppShared {
    pub fn new(db: Db) -> Result<Self, String> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("Failed to initialize Tokio runtime: {}", e))?;
        Ok(Self {
            db,
            rt: Arc::new(rt),
            is_auto_syncing: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn google_access_token(&self) -> Option<String> {
        self.db
            .get_setting("google_drive_token")
            .ok()
            .flatten()
            .filter(|s| !s.trim().is_empty())
    }

    pub fn set_google_access_token(&self, token: Option<&str>) {
        match token.filter(|s| !s.trim().is_empty()) {
            Some(t) => {
                let _ = self.db.set_setting("google_drive_token", t);
            }
            None => {
                let _ = self.db.delete_setting("google_drive_token");
            }
        }
    }

    pub fn google_client_id(&self) -> String {
        self.db
            .get_setting("google_client_id")
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    pub fn set_google_client_id(&self, id: &str) {
        let _ = self.db.set_setting("google_client_id", id.trim());
    }

    pub fn google_client_secret(&self) -> String {
        self.db
            .get_setting("google_client_secret")
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    pub fn set_google_client_secret(&self, secret: &str) {
        let _ = self.db.set_setting("google_client_secret", secret.trim());
    }

    pub fn google_drive_folder_name(&self) -> String {
        self.db
            .get_setting("google_drive_folder_name")
            .ok()
            .flatten()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Invoice Generator".to_string())
    }

    pub fn set_google_drive_folder_name(&self, name: &str) {
        let trimmed = name.trim();
        let val = if trimmed.is_empty() {
            "Invoice Generator"
        } else {
            trimmed
        };
        let _ = self.db.set_setting("google_drive_folder_name", val);
    }

    pub fn active_google_client_id(&self, override_id: Option<&str>) -> String {
        if let Some(id) = override_id.filter(|s| !s.trim().is_empty()) {
            return id.trim().to_string();
        }
        let saved = self.google_client_id();
        if !saved.trim().is_empty() {
            return saved.trim().to_string();
        }
        drive::default_google_client_id()
    }

    pub fn active_google_client_secret(&self, override_secret: Option<&str>) -> String {
        if let Some(sec) = override_secret.filter(|s| !s.trim().is_empty()) {
            return sec.trim().to_string();
        }
        let saved = self.google_client_secret();
        if !saved.trim().is_empty() {
            return saved.trim().to_string();
        }
        drive::default_google_client_secret()
    }

    pub fn is_dark_theme(&self) -> bool {
        self.db
            .get_setting("theme")
            .ok()
            .flatten()
            .map(|v| v != "light")
            .unwrap_or(true)
    }

    pub fn set_dark_theme(&self, dark: bool) {
        let _ = self
            .db
            .set_setting("theme", if dark { "dark" } else { "light" });
    }

    pub fn is_glass_enabled(&self) -> bool {
        self.db
            .get_setting("glass_mode")
            .ok()
            .flatten()
            .map(|v| v != "false")
            .unwrap_or(true)
    }

    pub fn set_glass_enabled(&self, enabled: bool) {
        let _ = self
            .db
            .set_setting("glass_mode", if enabled { "true" } else { "false" });
    }

    pub fn trigger_auto_sync(&self) {
        let Some(token) = self.google_access_token() else {
            return;
        };
        if self
            .is_auto_syncing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let db = self.db.clone();
        let folder = self.google_drive_folder_name();
        let flag = self.is_auto_syncing.clone();
        self.rt.spawn(async move {
            if let Err(err) =
                drive::perform_full_google_drive_sync(db, token, folder, |_| {}).await
            {
                log::warn!("Auto Drive sync background notice: {}", err);
            }
            flag.store(false, Ordering::SeqCst);
        });
    }

    pub fn build_payload_for_invoice(&self, inv: &InvoiceWithDetails) -> Result<InvoicePayload, String> {
        let profile = match inv.profile.clone() {
            Some(p) => Some(p),
            None => match inv.invoice.profile_id {
                Some(pid) => self.db.get_profile_by_id(pid)?.or(self.db.get_profile()?),
                None => self.db.get_profile()?,
            },
        };
        let custom_templates = self.db.get_custom_templates()?;
        let resolved_markup = templates::resolve_template_markup(
            inv.invoice.template_id.as_deref(),
            inv.invoice.template_markup.as_deref(),
            profile
                .as_ref()
                .and_then(|p| p.custom_typst_template.as_deref()),
            &custom_templates,
        );
        Ok(InvoicePayload::from_invoice(
            inv,
            profile.as_ref(),
            Some(resolved_markup),
        ))
    }
}

pub fn default_invoices_dir() -> PathBuf {
    let dir = dirs::document_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Invoices");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn sanitize_filename_part(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect()
}

pub fn prompt_and_export_pdf(
    payload: InvoicePayload,
    suggested_name: String,
    window: &mut Window,
    cx: &mut App,
    on_saved: Option<Box<dyn FnOnce(PathBuf, &mut Window, &mut App) + 'static>>,
) {
    let default_dir = default_invoices_dir();
    let rx = cx.prompt_for_new_path(&default_dir, Some(&suggested_name));

    window
        .spawn(cx, async move |cx| {
            let chosen_path = match rx.await {
                Ok(Ok(Some(path))) => path,
                Ok(Ok(None)) => return,
                Ok(Err(err)) => {
                    let _ = cx.update(|window, cx| {
                        window.push_notification(
                            Notification::error(format!("Save dialog error: {}", err))
                                .title("Export Failed"),
                            cx,
                        );
                    });
                    return;
                }
                Err(_) => return,
            };

            let res = cx
                .background_executor()
                .spawn(async move { typst::generate_pdf(&payload, &chosen_path) })
                .await;

            let _ = cx.update(|window, cx| match res {
                Ok(saved_path) => {
                    window.push_notification(
                        Notification::success(format!("Saved to:\n{}", saved_path.display()))
                            .title("Invoice PDF Exported"),
                        cx,
                    );
                    if let Some(cb) = on_saved {
                        cb(saved_path, window, cx);
                    }
                }
                Err(err) => {
                    window.push_notification(
                        Notification::error(err).title("Typst PDF Generation Error"),
                        cx,
                    );
                }
            });
        })
        .detach();
}
