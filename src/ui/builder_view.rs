use crate::models::{
    BankAccount, Counterparty, Currency, Invoice, InvoiceItem, InvoiceItemPayload, InvoicePayload,
    InvoiceStatus, InvoiceTemplate, InvoiceWithDetails, Profile,
};
use crate::number_to_words::number_to_words;
use crate::state::{ActiveView, AppShared, prompt_and_export_pdf, sanitize_filename_part};
use crate::templates;
use crate::typst;
use crate::ui::components::{
    SelectOption, card, create_language_combobox, field_label, is_glass_enabled,
    parse_hex_color, pill_badge, preview_canvas_bg, section_heading, status_badge, style_dialog,
};
use crate::ui::sidebar::AppEvent;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, StyledExt as _,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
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
use std::sync::Arc;
use std::time::Duration;

const UNIT_OPTIONS: &[&str] = &["Services", "Hours", "Units", "Pcs", "Days"];

struct LineItemRowState {
    description: Entity<InputState>,
    unit_select: Entity<SelectState<Vec<SelectOption>>>,
    unit_value: String,
    qty: Entity<InputState>,
    unit_price: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl LineItemRowState {
    fn from_item(
        item: &InvoiceItem,
        builder_entity: &Entity<InvoiceBuilderView>,
        window: &mut Window,
        cx: &mut Context<InvoiceBuilderView>,
    ) -> Self {
        let desc = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. Software Development Services")
                .default_value(item.description.clone())
        });
        let unit_val = if item.unit.trim().is_empty() {
            "Services".to_string()
        } else {
            item.unit.clone()
        };
        let mut unit_opts: Vec<SelectOption> = UNIT_OPTIONS
            .iter()
            .map(|u| SelectOption::new(*u, *u))
            .collect();
        if !UNIT_OPTIONS.contains(&unit_val.as_str()) {
            unit_opts.push(SelectOption::new(unit_val.clone(), unit_val.clone()));
        }
        let unit_ix = unit_opts
            .iter()
            .position(|o| o.value == unit_val)
            .unwrap_or(0);
        let unit_select = cx.new(|cx| {
            SelectState::new(unit_opts, Some(IndexPath::new(unit_ix)), window, cx)
        });

        let qty_str = if item.quantity == 0.0 {
            String::new()
        } else {
            format_num_input(item.quantity)
        };
        let price_str = if item.unit_price == 0.0 {
            String::new()
        } else {
            format_num_input(item.unit_price)
        };

        let qty = cx.new(|cx| InputState::new(window, cx).placeholder("1").default_value(qty_str));
        let unit_price = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("0.00")
                .default_value(price_str)
        });

        let weak_desc = builder_entity.downgrade();
        let sub_desc = cx.subscribe_in(&desc, window, move |_, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                let _ = weak_desc.update(cx, |this, cx| {
                    if !this.suppress_change {
                        this.schedule_preview_compile(window, cx);
                    }
                });
            }
        });

        let weak_qty = builder_entity.downgrade();
        let sub_qty = cx.subscribe_in(&qty, window, move |_, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                let _ = weak_qty.update(cx, |this, cx| {
                    if !this.suppress_change {
                        this.schedule_preview_compile(window, cx);
                        cx.notify();
                    }
                });
            }
        });

        let weak_price = builder_entity.downgrade();
        let sub_price =
            cx.subscribe_in(&unit_price, window, move |_, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let _ = weak_price.update(cx, |this, cx| {
                        if !this.suppress_change {
                            this.schedule_preview_compile(window, cx);
                            cx.notify();
                        }
                    });
                }
            });

        let weak_unit = builder_entity.downgrade();
        let unit_select_id = unit_select.entity_id();
        let sub_unit = cx.subscribe_in(
            &unit_select,
            window,
            move |_, _, event: &SelectEvent<Vec<SelectOption>>, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = event {
                    let val_clone = val.clone();
                    let _ = weak_unit.update(cx, |this, cx| {
                        for row in &mut this.items {
                            if row.unit_select.entity_id() == unit_select_id {
                                row.unit_value = val_clone.clone();
                            }
                        }
                        if !this.suppress_change {
                            this.schedule_preview_compile(window, cx);
                            cx.notify();
                        }
                    });
                }
            },
        );

        Self {
            description: desc,
            unit_select,
            unit_value: unit_val,
            qty,
            unit_price,
            _subs: vec![sub_desc, sub_qty, sub_price, sub_unit],
        }
    }

    fn parsed_qty(&self, cx: &App) -> f64 {
        self.qty
            .read(cx)
            .value()
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    }

    fn parsed_unit_price(&self, cx: &App) -> f64 {
        self.unit_price
            .read(cx)
            .value()
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    }

    fn row_amount(&self, cx: &App) -> f64 {
        let raw = self.parsed_qty(cx) * self.parsed_unit_price(cx);
        (raw * 100.0).round() / 100.0
    }

    fn to_invoice_item(&self, idx: usize, cx: &App) -> InvoiceItem {
        let qty = self.parsed_qty(cx);
        let unit_price = self.parsed_unit_price(cx);
        let amount = ((qty * unit_price) * 100.0).round() / 100.0;
        InvoiceItem {
            id: None,
            invoice_id: None,
            item_order: (idx + 1) as i64,
            description: self.description.read(cx).value().to_string(),
            unit: self.unit_value.clone(),
            unit_price,
            quantity: qty,
            amount,
        }
    }
}

fn format_num_input(val: f64) -> String {
    if (val - val.round()).abs() < 1e-6 {
        format!("{}", val.round() as i64)
    } else {
        format!("{:.2}", val)
    }
}

pub struct InvoiceBuilderView {
    shared: AppShared,
    editing_invoice_id: Option<i64>,
    status: InvoiceStatus,
    paid_date: Option<String>,
    profile: Option<Profile>,
    profiles: Vec<Profile>,
    counterparties: Vec<Counterparty>,
    bank_accounts: Vec<BankAccount>,
    custom_templates: Vec<InvoiceTemplate>,
    legacy_snapshot_markup: Option<String>,

    invoice_number_input: Entity<InputState>,
    issue_date_input: Entity<InputState>,
    due_date_input: Entity<InputState>,
    currency_select: Entity<SelectState<Vec<SelectOption>>>,
    template_select: Entity<SelectState<Vec<SelectOption>>>,
    profile_select: Entity<SelectState<Vec<SelectOption>>>,
    counterparty_select: Entity<SelectState<Vec<SelectOption>>>,
    bank_account_select: Entity<SelectState<Vec<SelectOption>>>,
    notes_input: Entity<TextareaState>,

    selected_currency: Currency,
    selected_template_id: String,
    active_template_markup: String,
    selected_profile_id: Option<i64>,
    selected_counterparty_id: Option<i64>,
    selected_bank_account_id: Option<i64>,
    items: Vec<LineItemRowState>,

    preview_pages: Vec<Arc<Image>>,
    preview_error: Option<String>,
    is_compiling: bool,
    is_saving: bool,
    preview_generation: u64,
    suppress_change: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AppEvent> for InvoiceBuilderView {}

impl InvoiceBuilderView {
    pub fn new(shared: AppShared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();

        let invoice_number_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("INV-202612-01"));
        let issue_date_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD").default_value(today));
        let due_date_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD (Optional)"));

        let curr_opts: Vec<SelectOption> = Currency::all()
            .iter()
            .map(|c| SelectOption::new(c.as_str(), c.label()))
            .collect();
        let currency_select =
            cx.new(|cx| SelectState::new(curr_opts, Some(IndexPath::new(0)), window, cx));

        let template_select = cx.new(|cx| {
            SelectState::new(
                vec![SelectOption::new("standard", "Standard Professional (Default)")],
                Some(IndexPath::new(0)),
                window,
                cx,
            )
            .searchable(true)
        });

        let profile_select =
            cx.new(|cx| SelectState::new(Vec::<SelectOption>::new(), None, window, cx));
        let counterparty_select = cx.new(|cx| {
            SelectState::new(Vec::<SelectOption>::new(), None, window, cx).searchable(true)
        });
        let bank_account_select =
            cx.new(|cx| SelectState::new(Vec::<SelectOption>::new(), None, window, cx));

        let notes_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(3)
                .placeholder("Enter payment instructions, terms or bank details note...")
        });

        let sub_inv_num = cx.subscribe_in(
            &invoice_number_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) && !this.suppress_change {
                    this.schedule_preview_compile(window, cx);
                    cx.notify();
                }
            },
        );
        let sub_issue_date = cx.subscribe_in(
            &issue_date_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) && !this.suppress_change {
                    if this.editing_invoice_id.is_none() {
                        let new_date = state.read(cx).value().trim().to_string();
                        if let Ok(next_num) = this.shared.db.get_next_invoice_number(Some(&new_date))
                        {
                            this.suppress_change = true;
                            this.invoice_number_input.update(cx, |s, cx| {
                                s.set_value(next_num, window, cx);
                            });
                            this.suppress_change = false;
                        }
                    }
                    this.schedule_preview_compile(window, cx);
                }
            },
        );
        let sub_due_date =
            cx.subscribe_in(&due_date_input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) && !this.suppress_change {
                    this.schedule_preview_compile(window, cx);
                }
            });
        let sub_notes =
            cx.subscribe_in(&notes_input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) && !this.suppress_change {
                    this.schedule_preview_compile(window, cx);
                }
            });
        let sub_curr = cx.subscribe_in(
            &currency_select,
            window,
            |this, _, event: &SelectEvent<Vec<SelectOption>>, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = event {
                    this.selected_currency = Currency::from_str_lossy(val);
                    if !this.suppress_change {
                        this.schedule_preview_compile(window, cx);
                        cx.notify();
                    }
                }
            },
        );
        let sub_tmpl = cx.subscribe_in(
            &template_select,
            window,
            |this, _, event: &SelectEvent<Vec<SelectOption>>, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = event {
                    this.apply_template_selection(val, window, cx);
                }
            },
        );
        let sub_profile = cx.subscribe_in(
            &profile_select,
            window,
            |this, _, event: &SelectEvent<Vec<SelectOption>>, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = event {
                    if let Ok(id) = val.parse::<i64>() {
                        this.apply_profile_selection(id, window, cx);
                    }
                }
            },
        );
        let sub_cp = cx.subscribe_in(
            &counterparty_select,
            window,
            |this, _, event: &SelectEvent<Vec<SelectOption>>, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = event {
                    if let Ok(id) = val.parse::<i64>() {
                        this.selected_counterparty_id = Some(id);
                        if !this.suppress_change {
                            this.schedule_preview_compile(window, cx);
                            cx.notify();
                        }
                    }
                }
            },
        );
        let sub_bank = cx.subscribe_in(
            &bank_account_select,
            window,
            |this, _, event: &SelectEvent<Vec<SelectOption>>, window, cx| {
                if let SelectEvent::Confirm(Some(val)) = event {
                    if let Ok(id) = val.parse::<i64>() {
                        this.selected_bank_account_id = Some(id);
                        if !this.suppress_change {
                            this.schedule_preview_compile(window, cx);
                            cx.notify();
                        }
                    }
                }
            },
        );

        let default_tmpl = templates::builtin_templates().remove(0);

        let mut view = Self {
            shared,
            editing_invoice_id: None,
            status: InvoiceStatus::Draft,
            paid_date: None,
            profile: None,
            profiles: Vec::new(),
            counterparties: Vec::new(),
            bank_accounts: Vec::new(),
            custom_templates: Vec::new(),
            legacy_snapshot_markup: None,
            invoice_number_input,
            issue_date_input,
            due_date_input,
            currency_select,
            template_select,
            profile_select,
            counterparty_select,
            bank_account_select,
            notes_input,
            selected_currency: Currency::GEL,
            selected_template_id: default_tmpl.id,
            active_template_markup: default_tmpl.typst_markup,
            selected_profile_id: None,
            selected_counterparty_id: None,
            selected_bank_account_id: None,
            items: Vec::new(),
            preview_pages: Vec::new(),
            preview_error: None,
            is_compiling: false,
            is_saving: false,
            preview_generation: 0,
            suppress_change: false,
            _subscriptions: vec![
                sub_inv_num,
                sub_issue_date,
                sub_due_date,
                sub_notes,
                sub_curr,
                sub_tmpl,
                sub_profile,
                sub_cp,
                sub_bank,
            ],
        };
        view.load_new(window, cx);
        view
    }

    fn reload_reference_data(&mut self) {
        self.profiles = self.shared.db.get_profiles().unwrap_or_default();
        self.profile = self
            .profiles
            .iter()
            .find(|p| p.is_default)
            .or_else(|| self.profiles.first())
            .cloned();
        self.bank_accounts = self.shared.db.get_bank_accounts().unwrap_or_default();
        self.counterparties = self.shared.db.get_counterparties().unwrap_or_default();
        self.custom_templates = self.shared.db.get_custom_templates().unwrap_or_default();
    }

    fn active_profile(&self) -> Option<&Profile> {
        self.selected_profile_id
            .and_then(|id| self.profiles.iter().find(|p| p.id == id))
            .or(self.profile.as_ref())
    }

    fn apply_profile_selection(
        &mut self,
        profile_id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prev_terms = self
            .active_profile()
            .and_then(|p| p.default_payment_terms.clone())
            .unwrap_or_default();

        self.selected_profile_id = Some(profile_id);
        let new_profile = self.profiles.iter().find(|p| p.id == profile_id).cloned();

        if let Some(p) = new_profile {
            self.profile = Some(p.clone());
            if self.editing_invoice_id.is_none() {
                let curr_notes = self.notes_input.read(cx).value().to_string();
                if curr_notes.trim().is_empty() || curr_notes.trim() == prev_terms.trim() {
                    let next_terms = p.default_payment_terms.clone().unwrap_or_default();
                    self.suppress_change = true;
                    self.notes_input
                        .update(cx, |s, cx| s.set_value(next_terms, window, cx));
                    self.suppress_change = false;
                }
            }
        }
        if !self.suppress_change {
            self.schedule_preview_compile(window, cx);
            cx.notify();
        }
    }

    fn sync_dropdowns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Template options
        let all_tmpls = templates::all_templates(&self.custom_templates);
        let mut tmpl_opts: Vec<SelectOption> = all_tmpls
            .iter()
            .map(|t| {
                SelectOption::new(
                    t.id.clone(),
                    format!("{} [{}] ({})", t.name, t.language_code(), t.badge),
                )
            })
            .collect();
        if self.selected_template_id == "active_custom"
            && !tmpl_opts.iter().any(|o| o.value == "active_custom")
        {
            tmpl_opts.push(SelectOption::new("active_custom", "Active Custom Template"));
        }
        if self.selected_template_id == "custom_snapshot"
            && !tmpl_opts.iter().any(|o| o.value == "custom_snapshot")
        {
            tmpl_opts.push(SelectOption::new(
                "custom_snapshot",
                "Saved Invoice Template",
            ));
        }

        let sel_tid = self.selected_template_id.clone();
        self.template_select.update(cx, |sel, cx| {
            sel.set_items(tmpl_opts, window, cx);
            sel.set_selected_value(&sel_tid, window, cx);
        });

        // Seller Business Profile options
        let prof_opts: Vec<SelectOption> = self
            .profiles
            .iter()
            .map(|p| {
                let def_tag = if p.is_default { " ★ Default" } else { "" };
                SelectOption::new(
                    p.id.to_string(),
                    format!(
                        "{} [{}] — {}{}",
                        p.display_label(),
                        p.language_code(),
                        p.business_name,
                        def_tag
                    ),
                )
            })
            .collect();
        let sel_prof = self.selected_profile_id.map(|id| id.to_string());
        self.profile_select.update(cx, |sel, cx| {
            sel.set_items(prof_opts, window, cx);
            if let Some(ref v) = sel_prof {
                sel.set_selected_value(v, window, cx);
            } else {
                sel.set_selected_index(None, window, cx);
            }
        });

        // Counterparty options
        let cp_opts: Vec<SelectOption> = self
            .counterparties
            .iter()
            .map(|c| {
                SelectOption::new(
                    c.id.to_string(),
                    format!("{} [{}] (Tax ID: {})", c.business_name, c.language_code(), c.tax_id),
                )
            })
            .collect();
        let sel_cp = self.selected_counterparty_id.map(|id| id.to_string());
        self.counterparty_select.update(cx, |sel, cx| {
            sel.set_items(cp_opts, window, cx);
            if let Some(ref v) = sel_cp {
                sel.set_selected_value(v, window, cx);
            } else {
                sel.set_selected_index(None, window, cx);
            }
        });

        // Bank options
        let ba_opts: Vec<SelectOption> = self
            .bank_accounts
            .iter()
            .map(|b| {
                let def_tag = if b.is_default { " ★ Default" } else { "" };
                SelectOption::new(
                    b.id.to_string(),
                    format!("{} ({}){}", b.account_label, b.bank_name, def_tag),
                )
            })
            .collect();
        let sel_ba = self.selected_bank_account_id.map(|id| id.to_string());
        self.bank_account_select.update(cx, |sel, cx| {
            sel.set_items(ba_opts, window, cx);
            if let Some(ref v) = sel_ba {
                sel.set_selected_value(v, window, cx);
            } else {
                sel.set_selected_index(None, window, cx);
            }
        });

        // Currency select
        let sel_curr = self.selected_currency.as_str().to_string();
        self.currency_select.update(cx, |sel, cx| {
            sel.set_selected_value(&sel_curr, window, cx);
        });
    }

    pub fn load_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_reference_data();
        self.editing_invoice_id = None;
        self.status = InvoiceStatus::Draft;
        self.paid_date = None;
        self.legacy_snapshot_markup = None;

        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let next_num = self
            .shared
            .db
            .get_next_invoice_number(Some(&today))
            .unwrap_or_else(|_| "INV-001".to_string());

        let def_currency = self
            .profile
            .as_ref()
            .map(|p| p.default_currency)
            .unwrap_or(Currency::GEL);
        let def_notes = self
            .profile
            .as_ref()
            .and_then(|p| p.default_payment_terms.clone())
            .unwrap_or_default();
        let def_bank_id = self
            .bank_accounts
            .iter()
            .find(|b| b.is_default)
            .or_else(|| self.bank_accounts.first())
            .map(|b| b.id);

        let profile_markup = self
            .profile
            .as_ref()
            .and_then(|p| p.custom_typst_template.as_deref());
        let def_tid = templates::resolve_default_template_id(profile_markup, &self.custom_templates);
        let def_markup = templates::resolve_template_markup(
            Some(&def_tid),
            None,
            profile_markup,
            &self.custom_templates,
        );

        self.selected_currency = def_currency;
        self.selected_profile_id = self.profile.as_ref().map(|p| p.id);
        self.selected_counterparty_id = None;
        self.selected_bank_account_id = def_bank_id;
        self.selected_template_id = def_tid;
        self.active_template_markup = def_markup;

        self.suppress_change = true;
        self.invoice_number_input
            .update(cx, |s, cx| s.set_value(next_num, window, cx));
        self.issue_date_input
            .update(cx, |s, cx| s.set_value(today, window, cx));
        self.due_date_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.notes_input
            .update(cx, |s, cx| s.set_value(def_notes, window, cx));
        self.sync_dropdowns(window, cx);

        let entity = cx.entity().clone();
        let default_item = InvoiceItem {
            id: None,
            invoice_id: None,
            item_order: 1,
            description: "Consulting Services".to_string(),
            unit: "Services".to_string(),
            unit_price: 1000.0,
            quantity: 1.0,
            amount: 1000.0,
        };
        self.items = vec![LineItemRowState::from_item(&default_item, &entity, window, cx)];
        self.suppress_change = false;

        self.schedule_preview_compile(window, cx);
        cx.notify();
    }

    pub fn load_invoice(
        &mut self,
        det: InvoiceWithDetails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reload_reference_data();
        let inv = &det.invoice;
        self.editing_invoice_id = inv.id;
        self.status = inv.status;
        self.paid_date = inv.paid_date.clone();
        self.selected_currency = inv.currency;
        self.selected_profile_id = inv
            .profile_id
            .filter(|pid| self.profiles.iter().any(|p| p.id == *pid))
            .or_else(|| self.profile.as_ref().map(|p| p.id));
        if let Some(pid) = self.selected_profile_id {
            if let Some(found) = self.profiles.iter().find(|p| p.id == pid).cloned() {
                self.profile = Some(found);
            }
        }
        self.selected_counterparty_id = Some(inv.counterparty_id);
        self.selected_bank_account_id = Some(inv.bank_account_id);

        let all_tmpls = templates::all_templates(&self.custom_templates);
        let profile_markup = self
            .profile
            .as_ref()
            .and_then(|p| p.custom_typst_template.as_deref());

        let (tid, markup, snapshot) = if let Some(saved_tid) = inv
            .template_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            if let Some(found) = all_tmpls.iter().find(|t| t.id == saved_tid) {
                (found.id.clone(), found.typst_markup.clone(), None)
            } else if let Some(saved_m) = inv
                .template_markup
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                (
                    "custom_snapshot".to_string(),
                    saved_m.to_string(),
                    Some(saved_m.to_string()),
                )
            } else {
                let def_tid =
                    templates::resolve_default_template_id(profile_markup, &self.custom_templates);
                let def_m = templates::resolve_template_markup(
                    Some(&def_tid),
                    None,
                    profile_markup,
                    &self.custom_templates,
                );
                (def_tid, def_m, None)
            }
        } else if let Some(saved_m) = inv
            .template_markup
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            if let Some(found) = templates::find_template_by_markup(saved_m, &all_tmpls) {
                (found.id.clone(), found.typst_markup.clone(), None)
            } else {
                (
                    "custom_snapshot".to_string(),
                    saved_m.to_string(),
                    Some(saved_m.to_string()),
                )
            }
        } else {
            let def_tid =
                templates::resolve_default_template_id(profile_markup, &self.custom_templates);
            let def_m = templates::resolve_template_markup(
                Some(&def_tid),
                None,
                profile_markup,
                &self.custom_templates,
            );
            (def_tid, def_m, None)
        };

        self.selected_template_id = tid;
        self.active_template_markup = markup;
        self.legacy_snapshot_markup = snapshot;

        self.suppress_change = true;
        self.invoice_number_input
            .update(cx, |s, cx| s.set_value(inv.invoice_number.clone(), window, cx));
        self.issue_date_input
            .update(cx, |s, cx| s.set_value(inv.issue_date.clone(), window, cx));
        self.due_date_input.update(cx, |s, cx| {
            s.set_value(inv.due_date.clone().unwrap_or_default(), window, cx)
        });
        self.notes_input.update(cx, |s, cx| {
            s.set_value(inv.notes.clone().unwrap_or_default(), window, cx)
        });
        self.sync_dropdowns(window, cx);

        let entity = cx.entity().clone();
        if det.items.is_empty() {
            let fallback = InvoiceItem {
                id: None,
                invoice_id: None,
                item_order: 1,
                description: String::new(),
                unit: "Services".to_string(),
                unit_price: 0.0,
                quantity: 1.0,
                amount: 0.0,
            };
            self.items = vec![LineItemRowState::from_item(&fallback, &entity, window, cx)];
        } else {
            self.items = det
                .items
                .iter()
                .map(|it| LineItemRowState::from_item(it, &entity, window, cx))
                .collect();
        }
        self.suppress_change = false;

        self.schedule_preview_compile(window, cx);
        cx.notify();
    }

    fn apply_template_selection(
        &mut self,
        template_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_template_id = template_id.to_string();
        if template_id == "custom_snapshot" {
            if let Some(m) = &self.legacy_snapshot_markup {
                self.active_template_markup = m.clone();
            }
        } else if template_id == "active_custom" {
            if let Some(m) = self
                .profile
                .as_ref()
                .and_then(|p| p.custom_typst_template.clone())
            {
                self.active_template_markup = m;
            }
        } else {
            let all = templates::all_templates(&self.custom_templates);
            if let Some(found) = all.into_iter().find(|t| t.id == template_id) {
                self.active_template_markup = found.typst_markup;
            }
        }
        if !self.suppress_change {
            self.schedule_preview_compile(window, cx);
            cx.notify();
        }
    }

    fn total_amount(&self, cx: &App) -> f64 {
        let sum: f64 = self.items.iter().map(|r| r.row_amount(cx)).sum();
        (sum * 100.0).round() / 100.0
    }

    fn build_current_payload(&self, cx: &App) -> InvoicePayload {
        let cp = self
            .selected_counterparty_id
            .and_then(|id| self.counterparties.iter().find(|c| c.id == id));
        let ba = self
            .selected_bank_account_id
            .and_then(|id| self.bank_accounts.iter().find(|b| b.id == id));
        let p = self.active_profile();

        let total = self.total_amount(cx);
        let words = number_to_words(total, self.selected_currency.as_str());
        let inv_num = self.invoice_number_input.read(cx).value().to_string();
        let issue_date = self.issue_date_input.read(cx).value().to_string();
        let due_date = self.due_date_input.read(cx).value().trim().to_string();
        let notes = self.notes_input.read(cx).value().to_string();

        InvoicePayload {
            invoice_number: if inv_num.trim().is_empty() {
                "INV-001".to_string()
            } else {
                inv_num
            },
            issue_date: if issue_date.trim().is_empty() {
                chrono::Local::now().format("%Y-%m-%d").to_string()
            } else {
                issue_date
            },
            due_date: if due_date.is_empty() {
                None
            } else {
                Some(due_date)
            },
            seller_name: p
                .map(|x| x.business_name.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Your Business Name".to_string()),
            seller_tax_id: p
                .map(|x| x.tax_id.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "123456789".to_string()),
            seller_address: p
                .map(|x| x.legal_address.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "123 Main Street, City, Country".to_string()),
            seller_language: p.and_then(|x| x.language.clone()),
            buyer_name: cp
                .map(|c| c.business_name.clone())
                .unwrap_or_else(|| "Select Counterparty".to_string()),
            buyer_tax_id: cp.map(|c| c.tax_id.clone()).unwrap_or_default(),
            buyer_director: cp.and_then(|c| c.director_name.clone()),
            buyer_address: cp.map(|c| c.legal_address.clone()).unwrap_or_default(),
            buyer_language: cp.and_then(|c| c.language.clone()),
            bank_account_label: ba.map(|b| b.account_label.clone()).unwrap_or_default(),
            bank_beneficiary: ba
                .map(|b| b.beneficiary_name.clone())
                .or_else(|| p.map(|x| x.business_name.clone()))
                .unwrap_or_default(),
            bank_name: ba.map(|b| b.bank_name.clone()).unwrap_or_default(),
            bank_address: ba.and_then(|b| b.bank_address.clone()),
            bank_iban: ba.map(|b| b.iban.clone()).unwrap_or_default(),
            bank_swift: ba.map(|b| b.swift_bic.clone()).unwrap_or_default(),
            intermediary_bank: ba.and_then(|b| b.intermediary_bank_name.clone()),
            intermediary_swift: ba.and_then(|b| b.intermediary_swift.clone()),
            currency: self.selected_currency.as_str().to_string(),
            total_amount: total,
            amount_in_words: words,
            notes: if notes.trim().is_empty() {
                None
            } else {
                Some(notes)
            },
            custom_typst_template: Some(self.active_template_markup.clone()),
            items: self
                .items
                .iter()
                .enumerate()
                .map(|(idx, row)| {
                    let item = row.to_invoice_item(idx, cx);
                    InvoiceItemPayload {
                        description: item.description,
                        unit: item.unit,
                        unit_price: item.unit_price,
                        quantity: item.quantity,
                        amount: item.amount,
                    }
                })
                .collect(),
        }
    }

    fn schedule_preview_compile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preview_generation += 1;
        let generation = self.preview_generation;
        self.is_compiling = true;
        self.preview_error = None;
        let payload = self.build_current_payload(cx);
        cx.notify();

        cx.spawn_in(window, async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(280))
                .await;

            let still_current = view
                .read_with(cx, |this, _| this.preview_generation == generation)
                .unwrap_or(false);
            if !still_current {
                return;
            }

            let res = cx
                .background_executor()
                .spawn(async move { typst::compile_preview_pngs(&payload) })
                .await;

            let _ = view.update(cx, |this, cx| {
                if this.preview_generation != generation {
                    return;
                }
                this.is_compiling = false;
                match res {
                    Ok(pngs) => {
                        this.preview_pages = pngs
                            .into_iter()
                            .map(|b| Arc::new(Image::from_bytes(ImageFormat::Png, b)))
                            .collect();
                        this.preview_error = None;
                    }
                    Err(err) => {
                        this.preview_error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn add_item_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.entity().clone();
        let blank = InvoiceItem {
            id: None,
            invoice_id: None,
            item_order: (self.items.len() + 1) as i64,
            description: String::new(),
            unit: "Services".to_string(),
            unit_price: 0.0,
            quantity: 1.0,
            amount: 0.0,
        };
        self.items
            .push(LineItemRowState::from_item(&blank, &entity, window, cx));
        self.schedule_preview_compile(window, cx);
        cx.notify();
    }

    fn remove_item_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.items.len() <= 1 || index >= self.items.len() {
            return;
        }
        self.items.remove(index);
        self.schedule_preview_compile(window, cx);
        cx.notify();
    }

    fn save_invoice_to_db(
        &mut self,
        forced_status: Option<InvoiceStatus>,
        forced_paid_date: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<i64> {
        let Some(cp_id) = self.selected_counterparty_id else {
            window.push_notification(
                Notification::warning("Please select a counterparty (buyer)."),
                cx,
            );
            return None;
        };
        let Some(ba_id) = self.selected_bank_account_id else {
            window.push_notification(
                Notification::warning("Please select a seller bank account."),
                cx,
            );
            return None;
        };

        let final_status = forced_status.unwrap_or(self.status);
        let final_paid_date = match forced_status {
            Some(InvoiceStatus::Paid) => forced_paid_date
                .or_else(|| Some(chrono::Local::now().format("%Y-%m-%d").to_string())),
            Some(InvoiceStatus::Draft) => None,
            None => self.paid_date.clone(),
        };

        let items: Vec<InvoiceItem> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, row)| row.to_invoice_item(i, cx))
            .collect();
        let total = self.total_amount(cx);
        let words = number_to_words(total, self.selected_currency.as_str());

        let invoice = Invoice {
            id: self.editing_invoice_id,
            invoice_number: self.invoice_number_input.read(cx).value().trim().to_string(),
            issue_date: self.issue_date_input.read(cx).value().trim().to_string(),
            due_date: Some(self.due_date_input.read(cx).value().trim().to_string())
                .filter(|s| !s.is_empty()),
            paid_date: final_paid_date.clone(),
            profile_id: self.selected_profile_id,
            counterparty_id: cp_id,
            bank_account_id: ba_id,
            currency: self.selected_currency,
            total_amount: total,
            amount_in_words: words,
            notes: Some(self.notes_input.read(cx).value().to_string()).filter(|s| !s.trim().is_empty()),
            status: final_status,
            template_id: Some(self.selected_template_id.clone()),
            template_markup: Some(self.active_template_markup.clone()),
            created_at: None,
        };

        self.is_saving = true;
        cx.notify();

        let result = self.shared.db.save_invoice(&invoice, &items);
        self.is_saving = false;

        match result {
            Ok(saved_id) => {
                self.editing_invoice_id = Some(saved_id);
                self.status = final_status;
                self.paid_date = final_paid_date;
                self.shared.trigger_auto_sync();
                cx.notify();
                Some(saved_id)
            }
            Err(err) => {
                window.push_notification(
                    Notification::error(format!("Failed to save invoice: {}", err)),
                    cx,
                );
                cx.notify();
                None
            }
        }
    }

    fn handle_save_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.save_invoice_to_db(None, None, window, cx).is_some() {
            window.push_notification(Notification::success("Invoice saved successfully!"), cx);
        }
    }

    fn handle_export_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.save_invoice_to_db(None, None, window, cx).is_none() {
            return;
        }
        let payload = self.build_current_payload(cx);
        let suggested = format!(
            "Invoice_{}.pdf",
            sanitize_filename_part(&payload.invoice_number)
        );
        prompt_and_export_pdf(payload, suggested, window, cx, None);
    }

    fn open_mark_paid_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let paid_date_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD").default_value(today));
        let view_handle = cx.entity().clone();
        let inv_num = self.invoice_number_input.read(cx).value().to_string();
        let total_display = format!(
            "{}{:.2}",
            self.selected_currency.symbol(),
            self.total_amount(cx)
        );

        window.open_dialog(cx, move |dialog, _, cx| {
            let paid_date_input = paid_date_input.clone();
            let paid_date_save = paid_date_input.clone();
            let view_save = view_handle.clone();
            let inv_num = inv_num.clone();
            let total_display = total_display.clone();

            style_dialog(dialog, cx)
                .title("Record Payment Date")
                .w(px(440.))
                .child(
                    v_flex()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "Specify the date when payment was received for invoice {}.",
                                    inv_num
                                )),
                        )
                        .child(
                            h_flex()
                                .p_3()
                                .rounded_md()
                                .border_1()
                                .border_color(cx.theme().border)
                                .bg(cx.theme().muted.opacity(0.4))
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Total Invoice Amount:"),
                                )
                                .child(div().text_sm().font_bold().child(total_display)),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(field_label("Payment Date (YYYY-MM-DD) *", cx))
                                .child(Input::new(&paid_date_input)),
                        ),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-builder-paid")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("confirm-builder-paid")
                                .primary()
                                .icon(Icon::new(LucideIcon::CircleCheck))
                                .label("Confirm Payment")
                                .on_click(move |_, window, cx| {
                                    let date_val =
                                        paid_date_save.read(cx).value().trim().to_string();
                                    if date_val.is_empty() {
                                        window.push_notification(
                                            Notification::warning("Please enter a payment date."),
                                            cx,
                                        );
                                        return;
                                    }
                                    window.close_dialog(cx);
                                    view_save.update(cx, |this, cx| {
                                        if let Some(id) = this.editing_invoice_id {
                                            if let Err(err) = this.shared.db.update_invoice_status(
                                                id,
                                                InvoiceStatus::Paid,
                                                Some(&date_val),
                                            ) {
                                                window.push_notification(
                                                    Notification::error(err),
                                                    cx,
                                                );
                                                return;
                                            }
                                            this.status = InvoiceStatus::Paid;
                                            this.paid_date = Some(date_val);
                                            this.shared.trigger_auto_sync();
                                            cx.notify();
                                            window.push_notification(
                                                Notification::success("Invoice marked as PAID."),
                                                cx,
                                            );
                                        } else if this
                                            .save_invoice_to_db(
                                                Some(InvoiceStatus::Paid),
                                                Some(date_val),
                                                window,
                                                cx,
                                            )
                                            .is_some()
                                        {
                                            window.push_notification(
                                                Notification::success("Invoice saved as PAID."),
                                                cx,
                                            );
                                        }
                                    });
                                }),
                        ),
                )
        });
    }

    fn open_inline_new_counterparty_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let default_lang = self
            .active_profile()
            .map(|p| p.language_code())
            .unwrap_or_else(|| "EN".to_string());
        let name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("e.g. Acme Client Corporation"));
        let language_combobox = create_language_combobox(
            self.shared.db.get_all_language_codes(),
            Some(&default_lang),
            window,
            cx,
        );
        let tax_input = cx.new(|cx| InputState::new(window, cx).placeholder("e.g. 987654321"));
        let director_input = cx.new(|cx| InputState::new(window, cx).placeholder("e.g. John Smith"));
        let email_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("e.g. billing@client.com"));
        let legal_addr_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("e.g. 456 Commercial Way, London, UK")
        });
        let actual_addr_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Physical address if different"));

        let view_handle = cx.entity().clone();
        let shared = self.shared.clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let name_input = name_input.clone();
            let language_combobox = language_combobox.clone();
            let tax_input = tax_input.clone();
            let director_input = director_input.clone();
            let email_input = email_input.clone();
            let legal_addr_input = legal_addr_input.clone();
            let actual_addr_input = actual_addr_input.clone();

            let name_s = name_input.clone();
            let lang_s = language_combobox.clone();
            let tax_s = tax_input.clone();
            let dir_s = director_input.clone();
            let email_s = email_input.clone();
            let legal_s = legal_addr_input.clone();
            let actual_s = actual_addr_input.clone();
            let view_s = view_handle.clone();
            let shared_s = shared.clone();

            style_dialog(dialog, cx)
                .title("Create Counterparty")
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
                                        .min_w_0()
                                        .gap_1()
                                        .child(field_label("Business / Client Name *", cx))
                                        .child(Input::new(&name_input)),
                                )
                                .child(
                                    v_flex()
                                        .w(px(130.))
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
                                        .child(field_label("Tax ID / INN / TIN *", cx))
                                        .child(Input::new(&tax_input)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("Director / Rep Person", cx))
                                        .child(Input::new(&director_input)),
                                ),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(field_label("Email Address (Optional)", cx))
                                .child(Input::new(&email_input)),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(field_label("Legal Address *", cx))
                                .child(Input::new(&legal_addr_input)),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(field_label("Actual Address (Optional)", cx))
                                .child(Input::new(&actual_addr_input)),
                        ),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-inline-cp")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("save-inline-cp")
                                .primary()
                                .icon(Icon::new(LucideIcon::Check))
                                .label("Save & Select")
                                .on_click(move |_, window, cx| {
                                    let bname = name_s.read(cx).value().trim().to_string();
                                    let tax = tax_s.read(cx).value().trim().to_string();
                                    let laddr = legal_s.read(cx).value().trim().to_string();
                                    if bname.is_empty() || tax.is_empty() || laddr.is_empty() {
                                        window.push_notification(
                                            Notification::warning("Please fill in Business Name, Tax ID, and Legal Address."),
                                            cx,
                                        );
                                        return;
                                    }

                                    let lang_val = lang_s
                                        .read(cx)
                                        .selected_value()
                                        .unwrap_or_else(|| "EN".to_string());
                                    let cp = Counterparty {
                                        id: 0,
                                        language: Some(if lang_val.is_empty() {
                                            "EN".to_string()
                                        } else {
                                            lang_val
                                        }),
                                        business_name: bname,
                                        tax_id: tax,
                                        director_name: Some(dir_s.read(cx).value().trim().to_string())
                                            .filter(|s| !s.is_empty()),
                                        email: Some(email_s.read(cx).value().trim().to_string())
                                            .filter(|s| !s.is_empty()),
                                        legal_address: laddr,
                                        actual_address: Some(
                                            actual_s.read(cx).value().trim().to_string(),
                                        )
                                        .filter(|s| !s.is_empty()),
                                        created_at: None,
                                    };

                                    match shared_s.db.save_counterparty(&cp) {
                                        Ok(new_id) => {
                                            window.close_dialog(cx);
                                            view_s.update(cx, |this, cx| {
                                                this.counterparties = this
                                                    .shared
                                                    .db
                                                    .get_counterparties()
                                                    .unwrap_or_default();
                                                this.selected_counterparty_id = Some(new_id);
                                                this.suppress_change = true;
                                                this.sync_dropdowns(window, cx);
                                                this.suppress_change = false;
                                                this.schedule_preview_compile(window, cx);
                                                cx.notify();
                                            });
                                        }
                                        Err(err) => {
                                            window.push_notification(Notification::error(err), cx);
                                        }
                                    }
                                }),
                        ),
                )
        });
    }
}

impl Render for InvoiceBuilderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let emerald = gpui::rgb(0x10b981);
        let inv_num = self.invoice_number_input.read(cx).value().to_string();
        let total_amount = self.total_amount(cx);
        let words = number_to_words(total_amount, self.selected_currency.as_str());

        let total_w = f32::from(window.viewport_size().width).max(900.0);
        let left_w = (total_w * 0.50).max(440.0);
        let right_w = (total_w - left_w).max(340.0);
        let page_width = (right_w - 88.0).clamp(280.0, 580.0);

        let selected_profile = self.active_profile().cloned();
        let selected_cp = self
            .selected_counterparty_id
            .and_then(|id| self.counterparties.iter().find(|c| c.id == id))
            .cloned();
        let selected_ba = self
            .selected_bank_account_id
            .and_then(|id| self.bank_accounts.iter().find(|b| b.id == id))
            .cloned();

        let all_tmpls = templates::all_templates(&self.custom_templates);
        let selected_tmpl_meta = all_tmpls
            .iter()
            .find(|t| t.id == self.selected_template_id)
            .cloned();
        let template_name = selected_tmpl_meta
            .as_ref()
            .map(|t| t.name.clone())
            .unwrap_or_else(|| {
                templates::resolve_template_name(
                    Some(&self.selected_template_id),
                    Some(&self.active_template_markup),
                    self.profile
                        .as_ref()
                        .and_then(|p| p.custom_typst_template.as_deref()),
                    &self.custom_templates,
                )
            });
        let template_accent = selected_tmpl_meta
            .as_ref()
            .map(|t| parse_hex_color(&t.accent_color))
            .unwrap_or_else(|| emerald.into());

        v_flex()
            .size_full()
            .overflow_hidden()
            // Top Navbar
            .child({
                let mut bar = h_flex()
                    .h(px(48.))
                    .gap_3()
                    .border_b_1()
                    .border_color(cx.theme().border.opacity(0.6))
                    .items_center()
                    .justify_between()
                    .flex_shrink_0()
                    .window_control_area(WindowControlArea::Drag);
                #[cfg(target_os = "macos")]
                {
                    bar = bar.pl(px(88.)).pr_6();
                }
                #[cfg(not(target_os = "macos"))]
                {
                    bar = bar.px_6();
                }
                bar
                    .child(
                        h_flex()
                            .min_w_0()
                            .items_center()
                            .gap_3()
                            .child(
                                Button::new("builder-back-ledger")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(LucideIcon::ArrowLeft))
                                    .label("Back to Ledger")
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(AppEvent::Navigate(ActiveView::Ledger));
                                    })),
                            )
                            .child(div().h(px(18.)).w(px(1.)).bg(cx.theme().border))
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        Icon::new(LucideIcon::FileText)
                                            .small()
                                            .text_color(cx.theme().primary),
                                    )
                                    .child(div().text_sm().font_bold().child(
                                        if self.editing_invoice_id.is_some() {
                                            "Edit Invoice"
                                        } else {
                                            "Create New Invoice"
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(emerald)
                                            .child(format!("({})", inv_num)),
                                    ),
                            )
                            .child(status_badge(self.status, cx))
                            .when_some(
                                self.paid_date
                                    .as_ref()
                                    .filter(|_| self.status == InvoiceStatus::Paid),
                                |this, pd| {
                                    this.child(pill_badge(format!("Paid: {}", pd), emerald.into()))
                                },
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .child(if self.status == InvoiceStatus::Paid {
                                Button::new("builder-revert-draft")
                                    .small()
                                    .icon(Icon::new(LucideIcon::RotateCcw))
                                    .label("Revert to Draft")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(id) = this.editing_invoice_id {
                                            if let Err(err) = this.shared.db.update_invoice_status(
                                                id,
                                                InvoiceStatus::Draft,
                                                None,
                                            ) {
                                                window.push_notification(
                                                    Notification::error(err),
                                                    cx,
                                                );
                                                return;
                                            }
                                            this.status = InvoiceStatus::Draft;
                                            this.paid_date = None;
                                            this.shared.trigger_auto_sync();
                                            cx.notify();
                                        } else {
                                            this.save_invoice_to_db(
                                                Some(InvoiceStatus::Draft),
                                                None,
                                                window,
                                                cx,
                                            );
                                        }
                                    }))
                            } else {
                                Button::new("builder-mark-paid")
                                    .small()
                                    .icon(
                                        Icon::new(LucideIcon::CircleCheck).text_color(emerald),
                                    )
                                    .label("Mark as Paid")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_mark_paid_modal(window, cx);
                                    }))
                            })
                            .child(
                                Button::new("builder-save-draft")
                                    .small()
                                    .disabled(self.is_saving)
                                    .icon(Icon::new(LucideIcon::Save))
                                    .label("Save Draft")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.handle_save_draft(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("builder-export-pdf")
                                    .primary()
                                    .small()
                                    .disabled(self.is_saving)
                                    .icon(Icon::new(LucideIcon::Download))
                                    .label("Export & Save PDF")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.handle_export_pdf(window, cx);
                                    })),
                            ),
                    )
            })
            // Split-Screen Body
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    // Left Column: Editor Forms
                    .child(
                        div()
                            .w(px(left_w))
                            .min_w(px(440.))
                            .flex_shrink_0()
                            .h_full()
                            .border_r_1()
                            .border_color(cx.theme().border)
                            .overflow_hidden()
                            .child(
                                v_flex()
                                    .w_full()
                                    .p_5()
                                    .gap_4()
                                    .overflow_y_scrollbar()
                            // Card 1: Metadata, Dates & Template
                            .child(
                                card(cx)
                                    .child(section_heading(
                                        "1. INVOICE METADATA, DATES & TEMPLATE",
                                        cx,
                                    ))
                                    .child(
                                        div()
                                            .grid()
                                            .grid_cols(2)
                                            .gap_3()
                                            .child(
                                                v_flex()
                                                    .min_w_0()
                                                    .gap_1()
                                                    .child(field_label("Invoice Number", cx))
                                                    .child(Input::new(&self.invoice_number_input).small()),
                                            )
                                            .child(
                                                v_flex()
                                                    .min_w_0()
                                                    .gap_1()
                                                    .child(field_label("Currency Override", cx))
                                                    .child(Select::new(&self.currency_select).small()),
                                            )
                                            .child(
                                                v_flex()
                                                    .min_w_0()
                                                    .gap_1()
                                                    .child(field_label("Issue Date *", cx))
                                                    .child(Input::new(&self.issue_date_input).small()),
                                            )
                                            .child(
                                                v_flex()
                                                    .min_w_0()
                                                    .gap_1()
                                                    .child(field_label("Due Date (Optional)", cx))
                                                    .child(Input::new(&self.due_date_input).small()),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .gap_1p5()
                                            .pt_1()
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .child(field_label("Invoice Template", cx))
                                                    .child(pill_badge(
                                                        template_name.clone(),
                                                        template_accent,
                                                    )),
                                            )
                                            .child(Select::new(&self.template_select).small()),
                                    ),
                            )
                            // Card 2: Parties & Bank Details
                            .child(
                                card(cx)
                                    .child(section_heading("2. PARTIES & BANK DETAILS", cx))
                                    .child(
                                        v_flex()
                                            .gap_2()
                                            .child(field_label("Seller Business Profile", cx))
                                            .child(
                                                Select::new(&self.profile_select)
                                                    .placeholder("-- Select Seller Business Profile --"),
                                            )
                                            .when_some(selected_profile, |this, prof| {
                                                let lang = prof.language_code();
                                                this.child(
                                                    v_flex()
                                                        .p_3()
                                                        .rounded_md()
                                                        .border_1()
                                                        .border_color(cx.theme().border)
                                                        .bg(cx.theme().muted.opacity(0.25))
                                                        .gap_1()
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
                                                                        .gap_1p5()
                                                                        .items_center()
                                                                        .child(
                                                                            Icon::new(
                                                                                LucideIcon::Building,
                                                                            )
                                                                            .xsmall()
                                                                            .text_color(
                                                                                cx.theme().primary,
                                                                            ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .min_w_0()
                                                                                .truncate()
                                                                                .text_xs()
                                                                                .font_semibold()
                                                                                .child(prof.business_name.clone()),
                                                                        ),
                                                                )
                                                                .child(pill_badge(
                                                                    lang,
                                                                    cx.theme().primary,
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(
                                                                    cx.theme().muted_foreground,
                                                                )
                                                                .child(format!(
                                                                    "Tax ID: {}",
                                                                    prof.tax_id
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(
                                                                    cx.theme().muted_foreground,
                                                                )
                                                                .child(prof.legal_address.clone()),
                                                        ),
                                                )
                                            }),
                                    )
                                    .child(
                                        v_flex()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .child(field_label("Counterparty (Buyer) *", cx))
                                                    .child(
                                                        Button::new("builder-new-cp")
                                                            .ghost()
                                                            .xsmall()
                                                            .icon(Icon::new(LucideIcon::Plus))
                                                            .label("New Counterparty")
                                                            .on_click(cx.listener(
                                                                |this, _, window, cx| {
                                                                    this.open_inline_new_counterparty_modal(
                                                                        window, cx,
                                                                    );
                                                                },
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                Select::new(&self.counterparty_select)
                                                    .placeholder("-- Select Counterparty / Buyer --"),
                                            )
                                            .when_some(selected_cp, |this, cp| {
                                                let cp_lang = cp.language_code();
                                                this.child(
                                                    v_flex()
                                                        .p_3()
                                                        .rounded_md()
                                                        .border_1()
                                                        .border_color(cx.theme().border)
                                                        .bg(cx.theme().muted.opacity(0.25))
                                                        .gap_1()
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
                                                                        .gap_1p5()
                                                                        .items_center()
                                                                        .child(
                                                                            Icon::new(LucideIcon::Building2)
                                                                                .xsmall()
                                                                                .text_color(cx.theme().primary),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .min_w_0()
                                                                                .truncate()
                                                                                .text_xs()
                                                                                .font_semibold()
                                                                                .child(cp.business_name),
                                                                        ),
                                                                )
                                                                .child(pill_badge(
                                                                    cp_lang,
                                                                    cx.theme().primary,
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(cx.theme().muted_foreground)
                                                                .child(format!("Tax ID: {}", cp.tax_id)),
                                                        )
                                                        .when_some(cp.director_name, |inner, d| {
                                                            inner.child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        cx.theme().muted_foreground,
                                                                    )
                                                                    .child(format!("Rep: {}", d)),
                                                            )
                                                        })
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(cx.theme().muted_foreground)
                                                                .child(cp.legal_address),
                                                        ),
                                                )
                                            }),
                                    )
                                    .child(
                                        v_flex()
                                            .gap_2()
                                            .child(field_label("Seller Bank Account *", cx))
                                            .child(
                                                Select::new(&self.bank_account_select)
                                                    .placeholder("-- Select Bank Account --"),
                                            )
                                            .when_some(selected_ba, |this, ba| {
                                                this.child(
                                                    v_flex()
                                                        .p_3()
                                                        .rounded_md()
                                                        .border_1()
                                                        .border_color(cx.theme().border)
                                                        .bg(cx.theme().muted.opacity(0.25))
                                                        .gap_1()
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
                                                                        .gap_1p5()
                                                                        .items_center()
                                                                        .child(
                                                                            Icon::new(
                                                                                LucideIcon::Landmark,
                                                                            )
                                                                            .xsmall()
                                                                            .text_color(
                                                                                cx.theme().primary,
                                                                            ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .min_w_0()
                                                                                .truncate()
                                                                                .text_xs()
                                                                                .font_semibold()
                                                                                .child(ba.bank_name),
                                                                        ),
                                                                )
                                                                .child(pill_badge(
                                                                    ba.account_label,
                                                                    cx.theme().primary,
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(cx.theme().muted_foreground)
                                                                .child(format!(
                                                                    "IBAN: {}  |  SWIFT: {}",
                                                                    ba.iban, ba.swift_bic
                                                                )),
                                                        ),
                                                )
                                            }),
                                    ),
                            )
                            // Card 3: Line Items & Calculations
                            .child(
                                card(cx)
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .child(section_heading(
                                                "3. LINE ITEMS & CALCULATIONS",
                                                cx,
                                            ))
                                            .child(
                                                Button::new("add-line-item")
                                                    .xsmall()
                                                    .icon(Icon::new(LucideIcon::Plus))
                                                    .label("Add Item Row")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.add_item_row(window, cx);
                                                    })),
                                            ),
                                    )
                                    .child(v_flex().gap_2p5().children(
                                        self.items.iter().enumerate().map(|(idx, row)| {
                                            let row_total = row.row_amount(cx);
                                            let can_remove = self.items.len() > 1;
                                            v_flex()
                                                .p_3()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(cx.theme().background.opacity(0.65))
                                                .gap_2()
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .items_end()
                                                        .child(
                                                            v_flex()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .gap_1()
                                                                .child(field_label(
                                                                    format!("Description #{}", idx + 1),
                                                                    cx,
                                                                ))
                                                                .child(
                                                                    Input::new(&row.description)
                                                                        .small(),
                                                                ),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(format!(
                                                                "rm-item-{}",
                                                                idx
                                                            )))
                                                            .ghost()
                                                            .xsmall()
                                                            .flex_shrink_0()
                                                            .disabled(!can_remove)
                                                            .icon(
                                                                Icon::new(LucideIcon::Trash)
                                                                    .text_color(cx.theme().danger),
                                                            )
                                                            .on_click(cx.listener(
                                                                move |this, _, window, cx| {
                                                                    this.remove_item_row(
                                                                        idx, window, cx,
                                                                    );
                                                                },
                                                            )),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .items_end()
                                                        .child(
                                                            v_flex()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .gap_1()
                                                                .child(field_label("Unit", cx))
                                                                .child(
                                                                    Select::new(&row.unit_select)
                                                                        .small(),
                                                                ),
                                                        )
                                                        .child(
                                                            v_flex()
                                                                .w(px(88.))
                                                                .flex_shrink_0()
                                                                .gap_1()
                                                                .child(field_label("Qty", cx))
                                                                .child(Input::new(&row.qty).small()),
                                                        )
                                                        .child(
                                                            v_flex()
                                                                .w(px(130.))
                                                                .flex_shrink_0()
                                                                .gap_1()
                                                                .child(field_label(
                                                                    format!(
                                                                        "Price ({})",
                                                                        self.selected_currency
                                                                            .as_str()
                                                                    ),
                                                                    cx,
                                                                ))
                                                                .child(
                                                                    Input::new(&row.unit_price)
                                                                        .small(),
                                                                ),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .pt_1()
                                                        .border_t_1()
                                                        .border_color(cx.theme().border.opacity(0.5))
                                                        .justify_end()
                                                        .gap_1p5()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(
                                                                    cx.theme().muted_foreground,
                                                                )
                                                                .child("Row Total:"),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_bold()
                                                                .text_color(emerald)
                                                                .child(format!(
                                                                    "{} {:.2}",
                                                                    self.selected_currency.as_str(),
                                                                    row_total
                                                                )),
                                                        ),
                                                )
                                        }),
                                    ))
                                    .child(
                                        v_flex()
                                            .p_3()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(emerald.opacity(0.3))
                                            .bg(emerald.opacity(0.08))
                                            .gap_1()
                                            .child(
                                                h_flex()
                                                    .flex_wrap()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_semibold()
                                                            .text_color(emerald)
                                                            .child("AMOUNT SPELLED OUT IN ENGLISH"),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_sm()
                                                            .font_bold()
                                                            .text_color(emerald)
                                                            .child(format!(
                                                                "Grand Total: {}{:.2}",
                                                                self.selected_currency.symbol(),
                                                                total_amount
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_medium()
                                                    .child(format!("\"{}\"", words)),
                                            ),
                                    ),
                            )
                            // Card 4: Payment Terms & Notes
                            .child(
                                card(cx)
                                    .child(section_heading(
                                        "4. PAYMENT TERMS & ADDITIONAL NOTES",
                                        cx,
                                    ))
                                    .child(Textarea::new(&self.notes_input).h(px(84.))),
                            ),
                            ),
                    )
                    // Right Column: Live Typst Preview
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .p_5()
                            .gap_3()
                            .bg(if is_glass_enabled(cx) {
                                Hsla::transparent_black()
                            } else {
                                cx.theme().background
                            })
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(section_heading("LIVE TYPST PREVIEW", cx))
                                            .child(pill_badge(template_name, template_accent)),
                                    )
                                    .when(self.is_compiling, |this| {
                                        this.child(
                                            div()
                                                .text_xs()
                                                .text_color(emerald)
                                                .child("Rendering..."),
                                        )
                                    }),
                            )
                            .child(if let Some(err) = &self.preview_error {
                                card(cx)
                                    .border_color(cx.theme().danger.opacity(0.5))
                                    .bg(cx.theme().danger.opacity(0.08))
                                    .p_6()
                                    .child(
                                        v_flex()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_bold()
                                                    .text_color(cx.theme().danger)
                                                    .child("Typst Preview Compilation Error"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().danger)
                                                    .child(err.clone()),
                                            ),
                                    )
                                    .into_any_element()
                            } else if self.preview_pages.is_empty() {
                                card(cx)
                                    .flex_1()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("Rendering live Typst document preview..."),
                                    )
                                    .into_any_element()
                            } else {
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(preview_canvas_bg(cx))
                                    .overflow_hidden()
                                    .child(
                                        v_flex()
                                            .w_full()
                                            .p_5()
                                            .gap_4()
                                            .items_center()
                                            .overflow_y_scrollbar()
                                            .children(self.preview_pages.iter().map(|page_img| {
                                                div()
                                                    .bg(gpui::white())
                                                    .rounded_sm()
                                                    .shadow_md()
                                                    .p_1()
                                                    .flex_shrink_0()
                                                    .child(
                                                        img(ImageSource::Image(page_img.clone()))
                                                            .w(px(page_width))
                                                            .object_fit(ObjectFit::Contain),
                                                    )
                                            })),
                                    )
                                    .into_any_element()
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .text_center()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Live preview rendered with dynamic Typst engine formatting."),
                            ),
                    ),
            )
    }
}
