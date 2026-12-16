use crate::drive;
use crate::models::{BankAccount, Currency, InvoiceTemplate, Profile};
use crate::state::{ActiveView, AppShared};
use crate::templates;
use crate::ui::components::{
    SelectOption, card, create_language_combobox, field_label, glass_border_color,
    is_glass_enabled, pill_badge, style_dialog,
};
use crate::ui::sidebar::AppEvent;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, StyledExt as _,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    combobox::Combobox,
    dialog::DialogFooter,
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    notification::Notification,
    scroll::ScrollableElement as _,
    select::{Select, SelectEvent, SelectState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;

pub struct SettingsView {
    shared: AppShared,
    profiles: Vec<Profile>,
    bank_accounts: Vec<BankAccount>,
    custom_templates: Vec<InvoiceTemplate>,
    google_client_id_input: Entity<InputState>,
    google_client_secret_input: Entity<InputState>,
    google_folder_input: Entity<InputState>,
    is_oauth_running: bool,
    is_syncing_drive: bool,
    sync_progress: String,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AppEvent> for SettingsView {}

impl SettingsView {
    pub fn new(shared: AppShared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let google_client_id_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Google OAuth Client ID (optional if set via env)")
                .default_value(shared.google_client_id())
        });
        let google_client_secret_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Google OAuth Client Secret (optional)")
                .default_value(shared.google_client_secret())
        });
        let google_folder_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Invoice Generator")
                .default_value(shared.google_drive_folder_name())
        });

        let sub_folder = cx.subscribe(&google_folder_input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let val = state.read(cx).value().to_string();
                this.shared.set_google_drive_folder_name(&val);
            }
        });

        let mut view = Self {
            shared,
            profiles: Vec::new(),
            bank_accounts: Vec::new(),
            custom_templates: Vec::new(),
            google_client_id_input,
            google_client_secret_input,
            google_folder_input,
            is_oauth_running: false,
            is_syncing_drive: false,
            sync_progress: String::new(),
            _subscriptions: vec![sub_folder],
        };
        view.reload(window, cx);
        view
    }

    pub fn reload(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.profiles = self.shared.db.get_profiles().unwrap_or_default();
        self.bank_accounts = self.shared.db.get_bank_accounts().unwrap_or_default();
        self.custom_templates = self.shared.db.get_custom_templates().unwrap_or_default();
        cx.notify();
    }

    fn default_profile(&self) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.is_default)
            .or_else(|| self.profiles.first())
    }

    fn open_profile_modal(
        &mut self,
        seed: Option<Profile>,
        is_edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editing_id = if is_edit {
            seed.as_ref().map(|p| p.id).unwrap_or(0)
        } else {
            0
        };
        let preserved_template = seed
            .as_ref()
            .and_then(|p| p.custom_typst_template.clone());
        let default_is_def = if is_edit {
            seed.as_ref().map(|p| p.is_default).unwrap_or(false)
        } else {
            self.profiles.is_empty()
        };

        let label_default = match (&seed, is_edit) {
            (Some(p), true) => p.profile_label.clone().unwrap_or_else(|| p.display_label()),
            (Some(p), false) => format!("{} (Copy)", p.display_label()),
            (None, _) => String::new(),
        };
        let initial_lang = if !is_edit && seed.is_some() {
            None
        } else {
            Some(
                seed.as_ref()
                    .and_then(|p| p.language.clone())
                    .unwrap_or_else(|| "EN".to_string()),
            )
        };
        let curr_default = seed
            .as_ref()
            .map(|p| p.default_currency)
            .unwrap_or(Currency::GEL);

        let label_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. Main Business (English) / (Georgian)")
                .default_value(label_default)
        });
        let language_combobox = create_language_combobox(
            self.shared.db.get_all_language_codes(),
            initial_lang.as_deref(),
            window,
            cx,
        );
        let business_name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. Acme Business Solutions LLC")
                .default_value(
                    seed.as_ref()
                        .map(|p| p.business_name.clone())
                        .unwrap_or_default(),
                )
        });
        let tax_id_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. 123456789")
                .default_value(seed.as_ref().map(|p| p.tax_id.clone()).unwrap_or_default())
        });
        let legal_address_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. 123 Main Street, City, Country")
                .default_value(
                    seed.as_ref()
                        .map(|p| p.legal_address.clone())
                        .unwrap_or_default(),
                )
        });
        let email_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. invoices@yourbusiness.com")
                .default_value(
                    seed.as_ref()
                        .and_then(|p| p.email.clone())
                        .unwrap_or_default(),
                )
        });

        let curr_opts: Vec<SelectOption> = Currency::all()
            .iter()
            .map(|c| SelectOption::new(c.as_str(), c.label()))
            .collect();
        let curr_ix = Currency::all()
            .iter()
            .position(|c| *c == curr_default)
            .unwrap_or(0);
        let currency_select =
            cx.new(|cx| SelectState::new(curr_opts, Some(IndexPath::new(curr_ix)), window, cx));
        let selected_currency_cell = Rc::new(Cell::new(curr_default));
        let curr_cell_sub = selected_currency_cell.clone();
        let sub_curr = cx.subscribe(
            &currency_select,
            move |_, _, event: &SelectEvent<Vec<SelectOption>>, _| {
                if let SelectEvent::Confirm(Some(val)) = event {
                    curr_cell_sub.set(Currency::from_str_lossy(val));
                }
            },
        );
        // Keep subscription alive inside the dialog closure by capturing it
        let sub_curr_rc = Rc::new(sub_curr);

        let terms_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(3)
                .placeholder("e.g. Payment due within 14 calendar days of invoice issuance.")
                .default_value(
                    seed.as_ref()
                        .and_then(|p| p.default_payment_terms.clone())
                        .unwrap_or_default(),
                )
        });
        let is_default_cell = Rc::new(Cell::new(default_is_def));
        let view_handle = cx.entity().clone();
        let shared = self.shared.clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let _keep_sub = sub_curr_rc.clone();
            let label_input = label_input.clone();
            let language_combobox = language_combobox.clone();
            let business_name_input = business_name_input.clone();
            let tax_id_input = tax_id_input.clone();
            let legal_address_input = legal_address_input.clone();
            let email_input = email_input.clone();
            let currency_select = currency_select.clone();
            let terms_input = terms_input.clone();
            let is_default_cb = is_default_cell.clone();
            let is_default_save = is_default_cell.clone();
            let curr_save = selected_currency_cell.clone();

            let label_s = label_input.clone();
            let lang_s = language_combobox.clone();
            let bname_s = business_name_input.clone();
            let tax_s = tax_id_input.clone();
            let addr_s = legal_address_input.clone();
            let email_s = email_input.clone();
            let terms_s = terms_input.clone();
            let tmpl_s = preserved_template.clone();
            let view_s = view_handle.clone();
            let shared_s = shared.clone();

            style_dialog(dialog, cx)
                .title(if is_edit {
                    "Edit Business Profile"
                } else {
                    "Add Business Profile"
                })
                .w(px(580.))
                .child(
                    v_flex()
                        .gap_3()
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Profile Label", cx))
                                        .child(Input::new(&label_input)),
                                )
                                .child(
                                    v_flex()
                                        .w(px(140.))
                                        .flex_shrink_0()
                                        .gap_1()
                                        .child(field_label("Language Code", cx))
                                        .child(
                                            Combobox::new(&language_combobox)
                                                .placeholder("Select...")
                                                .search_placeholder("Search or add...")
                                                .menu_width(px(180.)),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Legal Business Name *", cx))
                                        .child(Input::new(&business_name_input)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Tax ID / Personal ID / INN *", cx))
                                        .child(Input::new(&tax_id_input)),
                                ),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(field_label("Legal Address *", cx))
                                .child(Input::new(&legal_address_input)),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Business Contact Email (Optional)", cx))
                                        .child(Input::new(&email_input)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Default Currency", cx))
                                        .child(Select::new(&currency_select)),
                                ),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(field_label("Default Payment Terms & Notes", cx))
                                .child(Textarea::new(&terms_input).h(px(80.))),
                        )
                        .child(
                            Checkbox::new("profile-is-default")
                                .label("Set as default business profile")
                                .checked(is_default_cell.get())
                                .on_click(move |checked, window, _| {
                                    is_default_cb.set(*checked);
                                    window.refresh();
                                }),
                        ),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-profile")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("save-profile")
                                .primary()
                                .icon(Icon::new(LucideIcon::Check))
                                .label("Save Profile")
                                .on_click(move |_, window, cx| {
                                    let _keep = &_keep_sub;
                                    let bname = bname_s.read(cx).value().trim().to_string();
                                    let tax = tax_s.read(cx).value().trim().to_string();
                                    let addr = addr_s.read(cx).value().trim().to_string();
                                    if bname.is_empty() || tax.is_empty() || addr.is_empty() {
                                        window.push_notification(
                                            Notification::warning(
                                                "Please fill out Legal Business Name, Tax ID, and Legal Address (*).",
                                            ),
                                            cx,
                                        );
                                        return;
                                    }

                                    let label_val = label_s.read(cx).value().trim().to_string();
                                    let lang_val = lang_s
                                        .read(cx)
                                        .selected_value()
                                        .unwrap_or_else(|| "EN".to_string());
                                    let profile = Profile {
                                        id: editing_id,
                                        profile_label: if label_val.is_empty() {
                                            None
                                        } else {
                                            Some(label_val)
                                        },
                                        language: Some(if lang_val.is_empty() {
                                            "EN".to_string()
                                        } else {
                                            lang_val
                                        }),
                                        is_default: is_default_save.get(),
                                        business_name: bname,
                                        tax_id: tax,
                                        legal_address: addr,
                                        email: Some(email_s.read(cx).value().trim().to_string())
                                            .filter(|s| !s.is_empty()),
                                        default_currency: curr_save.get(),
                                        default_payment_terms: Some(
                                            terms_s.read(cx).value().trim().to_string(),
                                        )
                                        .filter(|s| !s.is_empty()),
                                        custom_typst_template: tmpl_s.clone(),
                                        created_at: None,
                                    };

                                    match shared_s.db.save_profile(&profile) {
                                        Ok(_) => {
                                            window.close_dialog(cx);
                                            view_s.update(cx, |v, cx| v.reload(window, cx));
                                            window.push_notification(
                                                Notification::success("Business profile saved!"),
                                                cx,
                                            );
                                        }
                                        Err(err) => {
                                            window.push_notification(
                                                Notification::error(err),
                                                cx,
                                            );
                                        }
                                    }
                                }),
                        ),
                )
        });
    }

    fn open_delete_profile_modal(
        &mut self,
        profile: Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view_handle = cx.entity().clone();
        let shared = self.shared.clone();
        let profile_id = profile.id;
        let label = profile.display_label();

        window.open_dialog(cx, move |dialog, _, cx| {
            let view_del = view_handle.clone();
            let shared_del = shared.clone();
            let desc = format!(
                "Are you sure you want to delete business profile \"{}\"? This action cannot be undone.",
                label
            );

            style_dialog(dialog, cx)
                .title("Delete Business Profile")
                .w(px(460.))
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_3()
                        .items_start()
                        .child(
                            Icon::new(LucideIcon::TriangleAlert)
                                .flex_shrink_0()
                                .mt_0p5()
                                .text_color(cx.theme().danger),
                        )
                        .child(div().flex_1().min_w_0().text_sm().child(desc)),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-del-profile")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("confirm-del-profile")
                                .danger()
                                .label("Delete")
                                .on_click(move |_, window, cx| {
                                    match shared_del.db.delete_profile(profile_id) {
                                        Ok(_) => {
                                            window.close_dialog(cx);
                                            view_del.update(cx, |v, cx| v.reload(window, cx));
                                            window.push_notification(
                                                Notification::success("Business profile deleted."),
                                                cx,
                                            );
                                        }
                                        Err(err) => {
                                            window.close_dialog(cx);
                                            window.push_notification(
                                                Notification::error(err)
                                                    .title("Cannot Delete Profile"),
                                                cx,
                                            );
                                        }
                                    }
                                }),
                        ),
                )
        });
    }

    fn reset_default_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut p = self.default_profile().cloned().unwrap_or(Profile {
            is_default: true,
            ..Default::default()
        });
        p.custom_typst_template = Some(templates::builtin_templates()[0].typst_markup.clone());
        match self.shared.db.save_profile(&p) {
            Ok(_) => {
                self.reload(window, cx);
                window.push_notification(
                    Notification::success("Default template reset to Standard Professional."),
                    cx,
                );
            }
            Err(err) => window.push_notification(Notification::error(err), cx),
        }
    }

    fn open_bank_modal(
        &mut self,
        existing: Option<BankAccount>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_edit = existing.is_some();
        let editing_id = existing.as_ref().map(|b| b.id).unwrap_or(0);
        let default_beneficiary = existing
            .as_ref()
            .map(|b| b.beneficiary_name.clone())
            .unwrap_or_else(|| {
                self.default_profile()
                    .map(|p| p.business_name.clone())
                    .unwrap_or_default()
            });
        let default_is_def = existing
            .as_ref()
            .map(|b| b.is_default)
            .unwrap_or_else(|| self.bank_accounts.is_empty());

        let label_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. Bank of Georgia GEL")
                .default_value(
                    existing
                        .as_ref()
                        .map(|b| b.account_label.clone())
                        .unwrap_or_default(),
                )
        });
        let beneficiary_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Beneficiary Name")
                .default_value(default_beneficiary)
        });
        let bank_name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. JSC Bank of Georgia")
                .default_value(
                    existing
                        .as_ref()
                        .map(|b| b.bank_name.clone())
                        .unwrap_or_default(),
                )
        });
        let bank_addr_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Bank Address (Optional)")
                .default_value(
                    existing
                        .as_ref()
                        .and_then(|b| b.bank_address.clone())
                        .unwrap_or_default(),
                )
        });
        let iban_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. GE29BG0000000123456789")
                .default_value(
                    existing
                        .as_ref()
                        .map(|b| b.iban.clone())
                        .unwrap_or_default(),
                )
        });
        let swift_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. BAGAGE22")
                .default_value(
                    existing
                        .as_ref()
                        .map(|b| b.swift_bic.clone())
                        .unwrap_or_default(),
                )
        });
        let inter_bank_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Intermediary Bank (Optional)")
                .default_value(
                    existing
                        .as_ref()
                        .and_then(|b| b.intermediary_bank_name.clone())
                        .unwrap_or_default(),
                )
        });
        let inter_swift_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Intermediary SWIFT (Optional)")
                .default_value(
                    existing
                        .as_ref()
                        .and_then(|b| b.intermediary_swift.clone())
                        .unwrap_or_default(),
                )
        });
        let is_default_cell = Rc::new(Cell::new(default_is_def));
        let view_handle = cx.entity().clone();
        let shared = self.shared.clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let label_input = label_input.clone();
            let beneficiary_input = beneficiary_input.clone();
            let bank_name_input = bank_name_input.clone();
            let bank_addr_input = bank_addr_input.clone();
            let iban_input = iban_input.clone();
            let swift_input = swift_input.clone();
            let inter_bank_input = inter_bank_input.clone();
            let inter_swift_input = inter_swift_input.clone();
            let is_default_cell_cb = is_default_cell.clone();
            let is_default_cell_save = is_default_cell.clone();

            let label_s = label_input.clone();
            let ben_s = beneficiary_input.clone();
            let bname_s = bank_name_input.clone();
            let baddr_s = bank_addr_input.clone();
            let iban_s = iban_input.clone();
            let swift_s = swift_input.clone();
            let ibank_s = inter_bank_input.clone();
            let iswift_s = inter_swift_input.clone();
            let view_save = view_handle.clone();
            let shared_save = shared.clone();

            style_dialog(dialog, cx)
                .title(if is_edit {
                    "Edit Bank Account"
                } else {
                    "Add Bank Account"
                })
                .w(px(540.))
                .child(
                    v_flex()
                        .gap_3()
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Account Label *", cx))
                                        .child(Input::new(&label_input)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Beneficiary Name *", cx))
                                        .child(Input::new(&beneficiary_input)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Bank Name *", cx))
                                        .child(Input::new(&bank_name_input)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Bank Address (Optional)", cx))
                                        .child(Input::new(&bank_addr_input)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("IBAN / Account No. *", cx))
                                        .child(Input::new(&iban_input)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("SWIFT / BIC *", cx))
                                        .child(Input::new(&swift_input)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Intermediary Bank (Optional)", cx))
                                        .child(Input::new(&inter_bank_input)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Intermediary SWIFT (Optional)", cx))
                                        .child(Input::new(&inter_swift_input)),
                                ),
                        )
                        .child(
                            Checkbox::new("bank-is-default")
                                .label("Set as default bank account")
                                .checked(is_default_cell.get())
                                .on_click(move |checked, window, _| {
                                    is_default_cell_cb.set(*checked);
                                    window.refresh();
                                }),
                        ),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-bank")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("save-bank")
                                .primary()
                                .icon(Icon::new(LucideIcon::Check))
                                .label("Save Bank Account")
                                .on_click(move |_, window, cx| {
                                    let acc_label = label_s.read(cx).value().trim().to_string();
                                    let ben = ben_s.read(cx).value().trim().to_string();
                                    let bname = bname_s.read(cx).value().trim().to_string();
                                    let iban = iban_s.read(cx).value().trim().to_string();
                                    let swift = swift_s.read(cx).value().trim().to_string();
                                    if acc_label.is_empty()
                                        || ben.is_empty()
                                        || bname.is_empty()
                                        || iban.is_empty()
                                        || swift.is_empty()
                                    {
                                        window.push_notification(
                                            Notification::warning(
                                                "Please fill out all required bank account fields (*).",
                                            ),
                                            cx,
                                        );
                                        return;
                                    }

                                    let account = BankAccount {
                                        id: editing_id,
                                        profile_id: 0,
                                        account_label: acc_label,
                                        beneficiary_name: ben,
                                        bank_name: bname,
                                        bank_address: Some(
                                            baddr_s.read(cx).value().trim().to_string(),
                                        )
                                        .filter(|s| !s.is_empty()),
                                        iban,
                                        swift_bic: swift,
                                        intermediary_bank_name: Some(
                                            ibank_s.read(cx).value().trim().to_string(),
                                        )
                                        .filter(|s| !s.is_empty()),
                                        intermediary_swift: Some(
                                            iswift_s.read(cx).value().trim().to_string(),
                                        )
                                        .filter(|s| !s.is_empty()),
                                        is_default: is_default_cell_save.get(),
                                    };

                                    match shared_save.db.save_bank_account(&account) {
                                        Ok(_) => {
                                            window.close_dialog(cx);
                                            view_save.update(cx, |v, cx| v.reload(window, cx));
                                            window.push_notification(
                                                Notification::success("Bank account saved!"),
                                                cx,
                                            );
                                        }
                                        Err(err) => {
                                            window.push_notification(
                                                Notification::error(err),
                                                cx,
                                            );
                                        }
                                    }
                                }),
                        ),
                )
        });
    }

    fn open_delete_bank_modal(
        &mut self,
        bank: BankAccount,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view_handle = cx.entity().clone();
        let shared = self.shared.clone();
        let bank_id = bank.id;
        let bank_label = bank.account_label.clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let view_del = view_handle.clone();
            let shared_del = shared.clone();
            let desc = format!(
                "Are you sure you want to delete bank account \"{}\"? This action cannot be undone.",
                bank_label
            );

            style_dialog(dialog, cx)
                .title("Delete Bank Account")
                .w(px(460.))
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_3()
                        .items_start()
                        .child(
                            Icon::new(LucideIcon::TriangleAlert)
                                .flex_shrink_0()
                                .mt_0p5()
                                .text_color(cx.theme().danger),
                        )
                        .child(div().flex_1().min_w_0().text_sm().child(desc)),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-del-bank")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("confirm-del-bank")
                                .danger()
                                .label("Delete")
                                .on_click(move |_, window, cx| {
                                    match shared_del.db.delete_bank_account(bank_id) {
                                        Ok(_) => {
                                            window.close_dialog(cx);
                                            view_del.update(cx, |v, cx| v.reload(window, cx));
                                            window.push_notification(
                                                Notification::success("Bank account deleted."),
                                                cx,
                                            );
                                        }
                                        Err(err) => {
                                            window.close_dialog(cx);
                                            window.push_notification(
                                                Notification::error(err)
                                                    .title("Cannot Delete Bank Account"),
                                                cx,
                                            );
                                        }
                                    }
                                }),
                        ),
                )
        });
    }

    fn handle_google_oauth(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_oauth_running {
            return;
        }
        let custom_id = self.google_client_id_input.read(cx).value().to_string();
        let custom_secret = self.google_client_secret_input.read(cx).value().to_string();
        let active_id = self.shared.active_google_client_id(Some(&custom_id));
        let active_secret = self
            .shared
            .active_google_client_secret(Some(&custom_secret));

        if !custom_id.trim().is_empty() {
            self.shared.set_google_client_id(&custom_id);
        }
        if !custom_secret.trim().is_empty() {
            self.shared.set_google_client_secret(&custom_secret);
        }

        self.is_oauth_running = true;
        cx.notify();

        let (tx, rx) = tokio::sync::oneshot::channel();
        self.shared.rt.spawn(async move {
            let res = drive::start_google_oauth(active_id, Some(active_secret)).await;
            let _ = tx.send(res);
        });

        cx.spawn_in(window, async move |view, cx| {
            let res = rx.await;
            let _ = view.update(cx, |this, cx| {
                this.is_oauth_running = false;
                if let Ok(Ok(tokens)) = &res {
                    this.shared.set_google_access_token(Some(&tokens.access_token));
                }
                cx.notify();
            });
            let _ = cx.update(|window, cx| match res {
                Ok(Ok(_)) => {
                    window.push_notification(
                        Notification::success("Google Drive authorization successful!"),
                        cx,
                    );
                }
                Ok(Err(err)) => {
                    window.push_notification(
                        Notification::error(err).title("Google OAuth Notice"),
                        cx,
                    );
                }
                Err(_) => {}
            });
        })
        .detach();
    }

    fn handle_full_drive_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(token) = self.shared.google_access_token() else {
            return;
        };
        if self.is_syncing_drive {
            return;
        }
        let folder = self.google_folder_input.read(cx).value().to_string();
        self.shared.set_google_drive_folder_name(&folder);
        let folder_name = self.shared.google_drive_folder_name();

        self.is_syncing_drive = true;
        self.sync_progress = "Connecting to Google Drive...".to_string();
        cx.notify();

        let db = self.shared.db.clone();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Result<String, String>>();
        self.shared.rt.spawn(async move {
            let tx_p = tx.clone();
            let res =
                drive::perform_full_google_drive_sync(db, token, folder_name.clone(), move |m| {
                    let _ = tx_p.send(Ok(m));
                })
                .await;
            match res {
                Ok(_) => {
                    let _ = tx.send(Ok(format!("__DONE__:{}", folder_name)));
                }
                Err(err) => {
                    let _ = tx.send(Err(err));
                }
            }
        });

        cx.spawn_in(window, async move |view, cx| {
            while let Some(msg) = rx.recv().await {
                let done = match msg {
                    Ok(text) => {
                        if let Some(folder) = text.strip_prefix("__DONE__:") {
                            let f = folder.to_string();
                            let _ = view.update(cx, |this, cx| {
                                this.is_syncing_drive = false;
                                this.sync_progress.clear();
                                cx.notify();
                            });
                            let _ = cx.update(|window, cx| {
                                window.push_notification(
                                    Notification::success(format!(
                                        "All invoices & summary exported to folder \"{}\".",
                                        f
                                    ))
                                    .title("Google Drive Sync Complete"),
                                    cx,
                                );
                            });
                            true
                        } else {
                            let _ = view.update(cx, |this, cx| {
                                this.sync_progress = text;
                                cx.notify();
                            });
                            false
                        }
                    }
                    Err(err) => {
                        let _ = view.update(cx, |this, cx| {
                            this.is_syncing_drive = false;
                            this.sync_progress.clear();
                            cx.notify();
                        });
                        let _ = cx.update(|window, cx| {
                            window.push_notification(
                                Notification::error(err).title("Drive Sync Error"),
                                cx,
                            );
                        });
                        true
                    }
                };
                if done {
                    break;
                }
            }
        })
        .detach();
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_connected = self.shared.google_access_token().is_some();
        let is_glass = is_glass_enabled(cx);
        let is_dark = cx.theme().is_dark();
        let active_tmpl_name = templates::resolve_template_name(
            None,
            None,
            self.default_profile()
                .and_then(|p| p.custom_typst_template.as_deref()),
            &self.custom_templates,
        );
        let emerald = gpui::rgb(0x10b981);

        div()
            .size_full()
            .overflow_hidden()
            .child(
                v_flex()
                    .w_full()
                    .p_6()
                    .gap_5()
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .window_control_area(WindowControlArea::Drag)
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(Icon::new(LucideIcon::Settings).text_color(cx.theme().primary))
                                    .child(div().text_xl().font_bold().child("Settings & Profiles")),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Configure your seller business profiles (including multi-language profiles), bank accounts, default template, and Google Drive."),
                            ),
                    )
                    // 1. Multi-Profile Seller Business Profiles Card
                    .child(
                        card(cx)
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(
                                                h_flex()
                                                    .gap_2()
                                                    .items_center()
                                                    .child(
                                                        Icon::new(LucideIcon::Building)
                                                            .small()
                                                            .text_color(cx.theme().primary),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_semibold()
                                                            .child("Seller Business Profiles"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child("Manage one or more business profiles — including localized versions in different languages (e.g. EN, KA, DE)."),
                                            ),
                                    )
                                    .child(
                                        Button::new("add-profile-btn")
                                            .primary()
                                            .small()
                                            .flex_shrink_0()
                                            .icon(Icon::new(LucideIcon::Plus))
                                            .label("Add Business Profile")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.open_profile_modal(None, false, window, cx);
                                            })),
                                    ),
                            )
                    .child(if self.profiles.is_empty() {
                        div()
                            .py_6()
                            .text_center()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("No business profiles configured yet. Click \"Add Business Profile\" to create your first seller profile.")
                            .into_any_element()
                    } else {
                        div()
                            .grid()
                            .grid_cols(2)
                            .gap_3()
                            .children(self.profiles.iter().map(|p| {
                                let p_id = p.id;
                                let p_dup = p.clone();
                                let p_edit = p.clone();
                                let p_del = p.clone();
                                let lang = p.language_code();

                                v_flex()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .p_4()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(if p.is_default {
                                        Hsla::from(emerald).opacity(0.50)
                                    } else if is_glass {
                                        glass_border_color(is_dark)
                                    } else {
                                        cx.theme().border
                                    })
                                    .bg(if is_glass {
                                        if is_dark {
                                            gpui::hsla(222. / 360., 0.42, 0.14, 0.48)
                                        } else {
                                            gpui::hsla(0.0, 0.0, 1.0, 0.56)
                                        }
                                    } else {
                                        cx.theme().background.opacity(0.6)
                                    })
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        v_flex()
                                            .min_w_0()
                                            .gap_1p5()
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .gap_1p5()
                                                            .items_center()
                                                            .overflow_hidden()
                                                            .child(
                                                                div()
                                                                    .min_w_0()
                                                                    .text_sm()
                                                                    .font_semibold()
                                                                    .truncate()
                                                                    .child(p.display_label()),
                                                            )
                                                            .child(pill_badge(
                                                                lang,
                                                                cx.theme().primary,
                                                            ))
                                                            .when(p.is_default, |this| {
                                                                this.child(pill_badge(
                                                                    "Default",
                                                                    emerald.into(),
                                                                ))
                                                            }),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .flex_shrink_0()
                                                            .gap_0p5()
                                                            .when(!p.is_default, |this| {
                                                                this.child(
                                                                    Button::new(SharedString::from(
                                                                        format!("def-prof-{}", p_id),
                                                                    ))
                                                                    .ghost()
                                                                    .small()
                                                                    .icon(
                                                                        Icon::new(LucideIcon::CircleCheck)
                                                                            .text_color(emerald),
                                                                    )
                                                                    .tooltip("Set as Default")
                                                                    .on_click(cx.listener(
                                                                        move |this, _, window, cx| {
                                                                            if let Err(err) = this
                                                                                .shared
                                                                                .db
                                                                                .set_default_profile(
                                                                                    p_id,
                                                                                )
                                                                            {
                                                                                window.push_notification(
                                                                                    Notification::error(err),
                                                                                    cx,
                                                                                );
                                                                            } else {
                                                                                this.reload(
                                                                                    window, cx,
                                                                                );
                                                                            }
                                                                        },
                                                                    )),
                                                                )
                                                            })
                                                            .child(
                                                                Button::new(SharedString::from(
                                                                    format!("dup-prof-{}", p_id),
                                                                ))
                                                                .ghost()
                                                                .small()
                                                                .icon(Icon::new(LucideIcon::Copy))
                                                                .tooltip("Duplicate for another language")
                                                                .on_click(cx.listener(
                                                                    move |this, _, window, cx| {
                                                                        this.open_profile_modal(
                                                                            Some(p_dup.clone()),
                                                                            false,
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    },
                                                                )),
                                                            )
                                                            .child(
                                                                Button::new(SharedString::from(
                                                                    format!("edit-prof-{}", p_id),
                                                                ))
                                                                .ghost()
                                                                .small()
                                                                .icon(
                                                                    Icon::new(LucideIcon::SquarePen)
                                                                        .text_color(cx.theme().primary),
                                                                )
                                                                .tooltip("Edit Profile")
                                                                .on_click(cx.listener(
                                                                    move |this, _, window, cx| {
                                                                        this.open_profile_modal(
                                                                            Some(p_edit.clone()),
                                                                            true,
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    },
                                                                )),
                                                            )
                                                            .child(
                                                                Button::new(SharedString::from(
                                                                    format!("del-prof-{}", p_id),
                                                                ))
                                                                .ghost()
                                                                .small()
                                                                .icon(
                                                                    Icon::new(LucideIcon::Trash)
                                                                        .text_color(cx.theme().danger),
                                                                )
                                                                .tooltip("Delete Profile")
                                                                .on_click(cx.listener(
                                                                    move |this, _, window, cx| {
                                                                        this.open_delete_profile_modal(
                                                                            p_del.clone(),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    },
                                                                )),
                                                            ),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_medium()
                                                    .child(p.business_name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(format!(
                                                        "Tax ID: {}  |  Currency: {}",
                                                        p.tax_id,
                                                        p.default_currency.as_str()
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(p.legal_address.clone()),
                                            )
                                            .when_some(p.email.clone(), |this, email| {
                                                this.child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(cx.theme().primary)
                                                        .child(email),
                                                )
                                            })
                                            .when_some(p.default_payment_terms.clone(), |this, terms| {
                                                this.child(
                                                    div()
                                                        .pt_1()
                                                        .border_t_1()
                                                        .border_color(cx.theme().border.opacity(0.5))
                                                        .text_xs()
                                                        .text_color(cx.theme().muted_foreground)
                                                        .truncate()
                                                        .child(format!("Terms: {}", terms)),
                                                )
                                            }),
                                    )
                            }))
                            .into_any_element()
                    }),
            )
            // 2. Bank Accounts Card
            .child(
                card(cx)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(
                                                Icon::new(LucideIcon::Landmark)
                                                    .small()
                                                    .text_color(cx.theme().primary),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .child("Seller Bank Accounts"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("Manage multi-bank accounts (GEL, EUR, USD, GBP) with IBAN, SWIFT, and Intermediary details."),
                                    ),
                            )
                            .child(
                                Button::new("add-bank-btn")
                                    .primary()
                                    .small()
                                    .flex_shrink_0()
                                    .icon(Icon::new(LucideIcon::Plus))
                                    .label("Add Bank Account")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_bank_modal(None, window, cx);
                                    })),
                            ),
                    )
                    .child(if self.bank_accounts.is_empty() {
                        div()
                            .py_6()
                            .text_center()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("No bank accounts configured yet. Click \"Add Bank Account\" to create your first bank profile.")
                            .into_any_element()
                    } else {
                        div()
                            .grid()
                            .grid_cols(2)
                            .gap_3()
                            .children(self.bank_accounts.iter().map(|b| {
                                let b_edit = b.clone();
                                let b_del = b.clone();
                                v_flex()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .p_4()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(if is_glass {
                                        glass_border_color(is_dark)
                                    } else {
                                        cx.theme().border
                                    })
                                    .bg(if is_glass {
                                        if is_dark {
                                            gpui::hsla(222. / 360., 0.42, 0.14, 0.48)
                                        } else {
                                            gpui::hsla(0.0, 0.0, 1.0, 0.56)
                                        }
                                    } else {
                                        cx.theme().background.opacity(0.6)
                                    })
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .gap_2()
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_sm()
                                                            .font_semibold()
                                                            .child(b.account_label.clone()),
                                                    )
                                                    .when(b.is_default, |this| {
                                                        this.child(pill_badge("Default", emerald.into()))
                                                    }),
                                            )
                                            .child(
                                                h_flex()
                                                    .flex_shrink_0()
                                                    .gap_1()
                                                    .child(
                                                        Button::new(SharedString::from(format!(
                                                            "edit-bank-{}",
                                                            b.id
                                                        )))
                                                        .ghost()
                                                        .small()
                                                        .icon(
                                                            Icon::new(LucideIcon::SquarePen)
                                                                .text_color(cx.theme().primary),
                                                        )
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                this.open_bank_modal(
                                                                    Some(b_edit.clone()),
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        )),
                                                    )
                                                    .child(
                                                        Button::new(SharedString::from(format!(
                                                            "del-bank-{}",
                                                            b.id
                                                        )))
                                                        .ghost()
                                                        .small()
                                                        .icon(
                                                            Icon::new(LucideIcon::Trash)
                                                                .text_color(cx.theme().danger),
                                                        )
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                this.open_delete_bank_modal(
                                                                    b_del.clone(),
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        )),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(b.bank_name.clone()),
                                    )
                                    .child(div().text_xs().font_semibold().child(format!("IBAN: {}", b.iban)))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(format!("SWIFT: {}", b.swift_bic)),
                                    )
                                    .when_some(b.intermediary_bank_name.clone(), |this, ib| {
                                        this.child(
                                            div()
                                                .pt_1()
                                                .border_t_1()
                                                .border_color(cx.theme().border.opacity(0.6))
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(format!(
                                                    "Intermediary: {} ({})",
                                                    ib,
                                                    b.intermediary_swift.as_deref().unwrap_or("")
                                                )),
                                        )
                                    })
                            }))
                            .into_any_element()
                    }),
            )
            // 3. Default Template Overview Card
            .child(
                card(cx)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(
                                                Icon::new(LucideIcon::LayoutTemplate)
                                                    .small()
                                                    .text_color(cx.theme().primary),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .child("Default PDF Invoice Template"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(format!(
                                                "Current default for new invoices: {} (you can also override per invoice in Builder).",
                                                active_tmpl_name
                                            )),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .gap_2()
                                    .child(
                                        Button::new("open-templates-lib")
                                            .primary()
                                            .small()
                                            .icon(Icon::new(LucideIcon::LayoutTemplate))
                                            .label("Open Templates Library")
                                            .on_click(cx.listener(|_, _, _, cx| {
                                                cx.emit(AppEvent::Navigate(ActiveView::Templates));
                                            })),
                                    )
                                    .child(
                                        Button::new("reset-default-tmpl")
                                            .small()
                                            .icon(Icon::new(LucideIcon::RotateCcw))
                                            .label("Reset to Standard")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.reset_default_template(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        h_flex().flex_wrap().gap_1p5().children(
                            templates::TEMPLATE_PLACEHOLDERS.iter().map(|tag| {
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(cx.theme().primary.opacity(0.25))
                                    .bg(cx.theme().primary.opacity(0.08))
                                    .text_xs()
                                    .text_color(cx.theme().primary)
                                    .child(*tag)
                            }),
                        ),
                    ),
            )
            // 4. Google Drive Card
            .child(
                card(cx)
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        Icon::new(LucideIcon::Cloud)
                                            .small()
                                            .text_color(cx.theme().primary),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .child("Google Drive Automatic Cloud Backup & Sync"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Google OAuth2 desktop authentication. Syncs your invoices ledger as a Google Sheet and uploads invoice PDFs."),
                            ),
                    )
                    .child(
                        h_flex()
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().muted.opacity(0.25))
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .child(
                                h_flex()
                                    .gap_2p5()
                                    .items_center()
                                    .child(if is_connected {
                                        pill_badge("Connected", emerald.into())
                                    } else {
                                        pill_badge("Not Connected", cx.theme().muted_foreground)
                                    })
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(if is_connected {
                                                "Your account is linked. Ledger sync and PDF uploads are enabled."
                                            } else {
                                                "Sign in to grant 1-click PDF upload permission."
                                            }),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("google-oauth-btn")
                                            .primary()
                                            .small()
                                            .disabled(self.is_oauth_running)
                                            .icon(Icon::new(LucideIcon::Cloud))
                                            .label(if self.is_oauth_running {
                                                "Waiting for browser..."
                                            } else if is_connected {
                                                "Re-authorize Google Drive"
                                            } else {
                                                "Sign in with Google Drive"
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.handle_google_oauth(window, cx);
                                            })),
                                    )
                                    .when(is_connected, |this| {
                                        this.child(
                                            Button::new("google-disconnect-btn")
                                                .danger()
                                                .small()
                                                .label("Disconnect")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.shared.set_google_access_token(None);
                                                    cx.notify();
                                                })),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .grid()
                            .grid_cols(2)
                            .gap_3()
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .gap_1()
                                    .child(field_label("OAuth Client ID (Optional override)", cx))
                                    .child(Input::new(&self.google_client_id_input).small()),
                            )
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .gap_1()
                                    .child(field_label("OAuth Client Secret (Optional)", cx))
                                    .child(Input::new(&self.google_client_secret_input).small()),
                            ),
                    )
                    .when(is_connected, |this| {
                        this.child(
                            v_flex()
                                .p_3()
                                .rounded_md()
                                .border_1()
                                .border_color(cx.theme().border)
                                .gap_2p5()
                                .child(
                                    h_flex()
                                        .gap_3()
                                        .items_end()
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .gap_1()
                                                .child(field_label("Target Google Drive Folder Name", cx))
                                                .child(Input::new(&self.google_folder_input).small()),
                                        )
                                        .child(
                                            Button::new("settings-drive-sync")
                                                .primary()
                                                .small()
                                                .disabled(self.is_syncing_drive)
                                                .icon(Icon::new(LucideIcon::RefreshCw))
                                                .label(if self.is_syncing_drive {
                                                    "Syncing..."
                                                } else {
                                                    "Sync Ledger & PDFs"
                                                })
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.handle_full_drive_sync(window, cx);
                                                })),
                                        ),
                                )
                                .when(self.is_syncing_drive, |inner| {
                                    inner.child(
                                        div()
                                            .text_xs()
                                            .text_color(emerald)
                                            .child(self.sync_progress.clone()),
                                    )
                                }),
                        )
                    })
                    .child(
                        h_flex()
                            .pt_2()
                            .border_t_1()
                            .border_color(cx.theme().border.opacity(0.5))
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("OAuth Scope: drive.file (Per-file restricted access)."),
                            )
                            .child(
                                Button::new("privacy-policy-link")
                                    .link()
                                    .xsmall()
                                    .icon(Icon::new(LucideIcon::ExternalLink))
                                    .label("View Privacy Policy")
                                    .on_click(|_, _, _| {
                                        let _ = open::that(
                                            "https://invoice-generator.pages.dev/privacy.html",
                                        );
                                    }),
                            ),
                    ),
            ),
            )
    }
}
