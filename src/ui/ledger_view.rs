use crate::drive;
use crate::models::{
    Counterparty, InvoiceFilter, InvoiceStatus, InvoiceTemplate, InvoiceWithDetails, Profile,
};
use crate::state::{AppShared, prompt_and_export_pdf, sanitize_filename_part};
use crate::templates;
use crate::ui::components::{
    SelectOption, card, field_label, glass_border_color, glass_card_shadows,
    glass_surface_gradient, is_glass_enabled, status_badge, style_dialog,
};
use crate::ui::sidebar::AppEvent;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, StyledExt as _,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::DialogFooter,
    h_flex,
    input::{Input, InputEvent, InputState},
    notification::Notification,
    scroll::ScrollableElement as _,
    select::{Select, SelectEvent, SelectState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub struct InvoicesLedgerView {
    shared: AppShared,
    invoices: Vec<InvoiceWithDetails>,
    counterparties: Vec<Counterparty>,
    profile: Option<Profile>,
    custom_templates: Vec<InvoiceTemplate>,
    start_date_input: Entity<InputState>,
    end_date_input: Entity<InputState>,
    counterparty_select: Entity<SelectState<Vec<SelectOption>>>,
    status_select: Entity<SelectState<Vec<SelectOption>>>,
    selected_counterparty_id: Option<i64>,
    selected_status: Option<InvoiceStatus>,
    is_syncing_drive: bool,
    sync_progress: String,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AppEvent> for InvoicesLedgerView {}

impl InvoicesLedgerView {
    pub fn new(shared: AppShared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let start_date_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD"));
        let end_date_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD"));

        let cp_options = vec![SelectOption::new("0", "All Buyers / Counterparties")];
        let counterparty_select = cx.new(|cx| {
            SelectState::new(cp_options, Some(IndexPath::new(0)), window, cx).searchable(true)
        });

        let status_options = vec![
            SelectOption::new("ALL", "All Statuses"),
            SelectOption::new("DRAFT", "DRAFT"),
            SelectOption::new("PAID", "PAID"),
        ];
        let status_select =
            cx.new(|cx| SelectState::new(status_options, Some(IndexPath::new(0)), window, cx));

        let sub_start = cx.subscribe(&start_date_input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.reload_invoices(cx);
            }
        });
        let sub_end = cx.subscribe(&end_date_input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.reload_invoices(cx);
            }
        });
        let sub_cp = cx.subscribe(
            &counterparty_select,
            |this, _, event: &SelectEvent<Vec<SelectOption>>, cx| {
                if let SelectEvent::Confirm(Some(val)) = event {
                    let parsed = val.parse::<i64>().unwrap_or(0);
                    this.selected_counterparty_id = if parsed > 0 { Some(parsed) } else { None };
                    this.reload_invoices(cx);
                }
            },
        );
        let sub_status = cx.subscribe(
            &status_select,
            |this, _, event: &SelectEvent<Vec<SelectOption>>, cx| {
                if let SelectEvent::Confirm(Some(val)) = event {
                    this.selected_status = match val.as_str() {
                        "DRAFT" => Some(InvoiceStatus::Draft),
                        "PAID" => Some(InvoiceStatus::Paid),
                        _ => None,
                    };
                    this.reload_invoices(cx);
                }
            },
        );

        let mut view = Self {
            shared,
            invoices: Vec::new(),
            counterparties: Vec::new(),
            profile: None,
            custom_templates: Vec::new(),
            start_date_input,
            end_date_input,
            counterparty_select,
            status_select,
            selected_counterparty_id: None,
            selected_status: None,
            is_syncing_drive: false,
            sync_progress: String::new(),
            _subscriptions: vec![sub_start, sub_end, sub_cp, sub_status],
        };
        view.reload(window, cx);
        view
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.profile = self.shared.db.get_profile().ok().flatten();
        self.custom_templates = self.shared.db.get_custom_templates().unwrap_or_default();
        self.counterparties = self.shared.db.get_counterparties().unwrap_or_default();

        let mut cp_options = vec![SelectOption::new("0", "All Buyers / Counterparties")];
        for cp in &self.counterparties {
            cp_options.push(SelectOption::new(
                cp.id.to_string(),
                format!("{} [{}]", cp.business_name, cp.language_code()),
            ));
        }
        let selected_val = self
            .selected_counterparty_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "0".to_string());

        self.counterparty_select.update(cx, |sel, cx| {
            sel.set_items(cp_options, window, cx);
            sel.set_selected_value(&selected_val, window, cx);
        });

        self.reload_invoices(cx);
    }

    pub fn reload_invoices(&mut self, cx: &mut Context<Self>) {
        let start = self.start_date_input.read(cx).value().trim().to_string();
        let end = self.end_date_input.read(cx).value().trim().to_string();
        let filter = InvoiceFilter {
            start_date: if start.is_empty() { None } else { Some(start) },
            end_date: if end.is_empty() { None } else { Some(end) },
            counterparty_id: self.selected_counterparty_id,
            status: self.selected_status,
        };
        match self.shared.db.get_invoices(&filter) {
            Ok(list) => self.invoices = list,
            Err(err) => log::error!("Failed to load invoices: {}", err),
        }
        cx.notify();
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_date_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.end_date_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.selected_counterparty_id = None;
        self.selected_status = None;
        self.counterparty_select.update(cx, |sel, cx| {
            sel.set_selected_value(&"0".to_string(), window, cx);
        });
        self.status_select.update(cx, |sel, cx| {
            sel.set_selected_value(&"ALL".to_string(), window, cx);
        });
        self.reload_invoices(cx);
    }

    fn handle_download_pdf(
        &self,
        det: &InvoiceWithDetails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.shared.build_payload_for_invoice(det) {
            Ok(payload) => {
                let suggested = format!(
                    "Invoice_{}.pdf",
                    sanitize_filename_part(&det.invoice.invoice_number)
                );
                prompt_and_export_pdf(payload, suggested, window, cx, None);
            }
            Err(err) => {
                window.push_notification(Notification::error(err), cx);
            }
        }
    }

    fn open_record_payment_modal(
        &mut self,
        det: InvoiceWithDetails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(inv_id) = det.invoice.id else {
            return;
        };
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let paid_date_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD").default_value(today));
        let view_handle = cx.entity().clone();
        let shared = self.shared.clone();
        let inv_number = det.invoice.invoice_number.clone();
        let total_str = format!(
            "{}{:.2}",
            det.invoice.currency.symbol(),
            det.invoice.total_amount
        );

        window.open_dialog(cx, move |dialog, _, cx| {
            let paid_date_input = paid_date_input.clone();
            let paid_date_save = paid_date_input.clone();
            let view_save = view_handle.clone();
            let shared_save = shared.clone();
            let inv_num = inv_number.clone();
            let total_display = total_str.clone();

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
                            Button::new("cancel-paid")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("confirm-paid")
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
                                    match shared_save.db.update_invoice_status(
                                        inv_id,
                                        InvoiceStatus::Paid,
                                        Some(&date_val),
                                    ) {
                                        Ok(_) => {
                                            shared_save.trigger_auto_sync();
                                            window.close_dialog(cx);
                                            view_save.update(cx, |v, cx| v.reload_invoices(cx));
                                            window.push_notification(
                                                Notification::success("Invoice marked as PAID."),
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

    fn open_delete_modal(
        &mut self,
        det: InvoiceWithDetails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(inv_id) = det.invoice.id else {
            return;
        };
        let inv_number = det.invoice.invoice_number.clone();
        let view_handle = cx.entity().clone();
        let shared = self.shared.clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let view_del = view_handle.clone();
            let shared_del = shared.clone();
            let desc = format!(
                "Are you sure you want to delete invoice \"{}\"? This action cannot be undone.",
                inv_number
            );

            style_dialog(dialog, cx)
                .title("Delete Invoice")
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
                            Button::new("cancel-del-inv")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("confirm-del-inv")
                                .danger()
                                .label("Delete")
                                .on_click(move |_, window, cx| {
                                    match shared_del.db.delete_invoice(inv_id) {
                                        Ok(_) => {
                                            shared_del.trigger_auto_sync();
                                            window.close_dialog(cx);
                                            view_del.update(cx, |v, cx| v.reload_invoices(cx));
                                            window.push_notification(
                                                Notification::success("Invoice deleted."),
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

    fn handle_drive_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(token) = self.shared.google_access_token() else {
            window.push_notification(
                Notification::warning("Please connect your Google Drive in Settings first."),
                cx,
            );
            return;
        };
        if self.is_syncing_drive {
            return;
        }
        self.is_syncing_drive = true;
        self.sync_progress = "Connecting to Google Drive...".to_string();
        cx.notify();

        let db = self.shared.db.clone();
        let folder = self.shared.google_drive_folder_name();
        let rt = self.shared.rt.clone();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Result<String, String>>();
        rt.spawn(async move {
            let tx_prog = tx.clone();
            let res = drive::perform_full_google_drive_sync(db, token, folder.clone(), move |msg| {
                let _ = tx_prog.send(Ok(msg));
            })
            .await;
            match res {
                Ok(_) => {
                    let _ = tx.send(Ok(format!("__DONE__:{}", folder)));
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
                            let folder_name = folder.to_string();
                            let _ = view.update(cx, |this, cx| {
                                this.is_syncing_drive = false;
                                this.sync_progress.clear();
                                cx.notify();
                            });
                            let _ = cx.update(|window, cx| {
                                window.push_notification(
                                    Notification::success(format!(
                                        "All invoices & summary exported to \"{}\".",
                                        folder_name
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

impl Render for InvoicesLedgerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_drive_connected = self.shared.google_access_token().is_some();
        let is_glass = is_glass_enabled(cx);
        let is_dark = cx.theme().is_dark();
        let emerald = gpui::rgb(0x10b981);
        let profile_default_markup = self
            .profile
            .as_ref()
            .and_then(|p| p.custom_typst_template.as_deref());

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
                        h_flex()
                            .window_control_area(WindowControlArea::Drag)
                            .justify_between()
                            .items_center()
                            .gap_4()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(div().text_xl().font_bold().child("Invoices Ledger"))
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("Track, filter, export, and sync all generated invoices to Google Drive."),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .gap_2p5()
                            .when(is_drive_connected, |this| {
                                this.child(
                                    Button::new("ledger-sync-drive")
                                        .small()
                                        .disabled(self.is_syncing_drive)
                                        .icon(Icon::new(LucideIcon::Cloud).text_color(emerald))
                                        .label(if self.is_syncing_drive {
                                            "Syncing to Drive..."
                                        } else {
                                            "Sync to Google Drive"
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.handle_drive_sync(window, cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("ledger-create-inv")
                                    .primary()
                                    .icon(Icon::new(LucideIcon::Plus))
                                    .label("Create New Invoice")
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(AppEvent::CreateInvoice);
                                    })),
                            ),
                    ),
            )
            .when(self.is_syncing_drive, |this| {
                this.child(
                    h_flex()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(emerald.opacity(0.4))
                        .bg(emerald.opacity(0.1))
                        .gap_2()
                        .items_center()
                        .child(Icon::new(LucideIcon::RefreshCw).small().text_color(emerald))
                        .child(div().text_xs().text_color(emerald).child(
                            if self.sync_progress.is_empty() {
                                "Syncing with Google Drive...".to_string()
                            } else {
                                self.sync_progress.clone()
                            },
                        )),
                )
            })
            .child(
                card(cx)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        Icon::new(LucideIcon::Funnel)
                                            .small()
                                            .text_color(cx.theme().primary),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .child("Filter & Search Engine"),
                                    ),
                            )
                            .child(
                                Button::new("clear-filters-btn")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(LucideIcon::RotateCcw))
                                    .label("Reset Filters")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.clear_filters(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .grid()
                            .grid_cols(4)
                            .gap_3()
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .gap_1()
                                    .child(field_label("Start Date", cx))
                                    .child(Input::new(&self.start_date_input).small().cleanable(true)),
                            )
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .gap_1()
                                    .child(field_label("End Date", cx))
                                    .child(Input::new(&self.end_date_input).small().cleanable(true)),
                            )
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .gap_1()
                                    .child(field_label("Counterparty (Buyer)", cx))
                                    .child(Select::new(&self.counterparty_select).small()),
                            )
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .gap_1()
                                    .child(field_label("Status", cx))
                                    .child(Select::new(&self.status_select).small()),
                            ),
                    ),
            )
            .child({
                let table_wrap = v_flex().w_full().overflow_hidden().border_1();
                let table_wrap = if is_glass {
                    table_wrap
                        .rounded_xl()
                        .border_color(glass_border_color(is_dark))
                        .bg(glass_surface_gradient(is_dark))
                        .shadow(glass_card_shadows(is_dark))
                } else {
                    table_wrap
                        .rounded_lg()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().popover)
                };
                table_wrap
                    .child(
                        h_flex()
                            .px_4()
                            .py_2p5()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().muted.opacity(0.5))
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().muted_foreground)
                            .child(div().w(px(128.)).flex_shrink_0().pr_2().child("Invoice No."))
                            .child(div().flex_1().min_w(px(100.)).pr_2().child("Buyer / Counterparty"))
                            .child(div().w(px(86.)).flex_shrink_0().child("Issue Date"))
                            .child(div().w(px(116.)).flex_shrink_0().pr_2().child("Template"))
                            .child(div().w(px(82.)).flex_shrink_0().child("Status"))
                            .child(div().w(px(116.)).flex_shrink_0().text_right().pr_2().child("Total"))
                            .child(div().w(px(152.)).flex_shrink_0().text_right().child("Actions")),
                    )
                    .child(if self.invoices.is_empty() {
                        v_flex()
                            .py_12()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .child(
                                Icon::new(LucideIcon::FileText)
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("No invoices found matching the current filters."),
                            )
                            .into_any_element()
                    } else {
                        v_flex()
                            .children(self.invoices.iter().map(|det| {
                                let inv = &det.invoice;
                                let inv_id = inv.id.unwrap_or(0);
                                let det_edit_num = det.clone();
                                let det_edit_btn = det.clone();
                                let det_pdf = det.clone();
                                let det_paid = det.clone();
                                let det_del = det.clone();

                                let tmpl_name = templates::resolve_template_name(
                                    inv.template_id.as_deref(),
                                    inv.template_markup.as_deref(),
                                    profile_default_markup,
                                    &self.custom_templates,
                                );

                                h_flex()
                                    .px_4()
                                    .py_3()
                                    .border_b_1()
                                    .border_color(cx.theme().border.opacity(0.6))
                                    .items_center()
                                    .hover(|s| s.bg(cx.theme().muted.opacity(0.25)))
                                    .child(
                                        h_flex()
                                            .w(px(128.))
                                            .flex_shrink_0()
                                            .pr_2()
                                            .overflow_hidden()
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "inv-link-{}",
                                                    inv_id
                                                )))
                                                .link()
                                                .small()
                                                .px_0()
                                                .label(inv.invoice_number.clone())
                                                .on_click(cx.listener(move |_, _, _, cx| {
                                                    cx.emit(AppEvent::EditInvoice(det_edit_num.clone()));
                                                })),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w(px(100.))
                                            .overflow_hidden()
                                            .pr_2()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_medium()
                                                    .truncate()
                                                    .child(
                                                        det.counterparty
                                                            .as_ref()
                                                            .map(|c| c.business_name.clone())
                                                            .unwrap_or_else(|| "N/A".to_string()),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .truncate()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(format!(
                                                        "Tax ID: {}  ·  {}",
                                                        det.counterparty
                                                            .as_ref()
                                                            .map(|c| c.tax_id.as_str())
                                                            .unwrap_or("-"),
                                                        det.counterparty
                                                            .as_ref()
                                                            .map(|c| c.language_code())
                                                            .unwrap_or_else(|| "EN".to_string()),
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(86.))
                                            .flex_shrink_0()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(inv.issue_date.clone()),
                                    )
                                    .child(
                                        h_flex()
                                            .w(px(116.))
                                            .flex_shrink_0()
                                            .overflow_hidden()
                                            .pr_2()
                                            .child(
                                                h_flex()
                                                    .max_w_full()
                                                    .overflow_hidden()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_full()
                                                    .border_1()
                                                    .border_color(cx.theme().primary.opacity(0.4))
                                                    .bg(cx.theme().primary.opacity(0.12))
                                                    .text_xs()
                                                    .font_medium()
                                                    .text_color(cx.theme().primary)
                                                    .child(div().min_w_0().truncate().child(tmpl_name)),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .w(px(82.))
                                            .flex_shrink_0()
                                            .gap_0p5()
                                            .items_start()
                                            .child(status_badge(inv.status, cx))
                                            .when_some(
                                                inv.paid_date
                                                    .as_ref()
                                                    .filter(|_| inv.status == InvoiceStatus::Paid),
                                                |this, pd| {
                                                    this.child(
                                                        div()
                                                            .text_xs()
                                                            .truncate()
                                                            .text_color(emerald)
                                                            .child(format!("Paid: {}", pd)),
                                                    )
                                                },
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(116.))
                                            .flex_shrink_0()
                                            .text_right()
                                            .pr_2()
                                            .whitespace_nowrap()
                                            .text_sm()
                                            .font_bold()
                                            .child(format!(
                                                "{}{:.2}",
                                                inv.currency.symbol(),
                                                inv.total_amount
                                            )),
                                    )
                                    .child(
                                        h_flex()
                                            .w(px(152.))
                                            .flex_shrink_0()
                                            .justify_end()
                                            .gap_1()
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "pdf-{}",
                                                    inv_id
                                                )))
                                                .ghost()
                                                .small()
                                                .icon(
                                                    Icon::new(LucideIcon::Download)
                                                        .text_color(cx.theme().primary),
                                                )
                                                .tooltip("Export / Download PDF")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.handle_download_pdf(&det_pdf, window, cx);
                                                })),
                                            )
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "edit-{}",
                                                    inv_id
                                                )))
                                                .ghost()
                                                .small()
                                                .icon(
                                                    Icon::new(LucideIcon::SquarePen)
                                                        .text_color(cx.theme().primary),
                                                )
                                                .tooltip("Edit Invoice")
                                                .on_click(cx.listener(move |_, _, _, cx| {
                                                    cx.emit(AppEvent::EditInvoice(
                                                        det_edit_btn.clone(),
                                                    ));
                                                })),
                                            )
                                            .child(if inv.status == InvoiceStatus::Paid {
                                                Button::new(SharedString::from(format!(
                                                    "status-{}",
                                                    inv_id
                                                )))
                                                .ghost()
                                                .small()
                                                .icon(Icon::new(LucideIcon::RotateCcw))
                                                .tooltip("Revert to Draft")
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        if let Err(err) = this
                                                            .shared
                                                            .db
                                                            .update_invoice_status(
                                                                inv_id,
                                                                InvoiceStatus::Draft,
                                                                None,
                                                            )
                                                        {
                                                            window.push_notification(
                                                                Notification::error(err),
                                                                cx,
                                                            );
                                                        } else {
                                                            this.shared.trigger_auto_sync();
                                                            this.reload_invoices(cx);
                                                        }
                                                    },
                                                ))
                                            } else {
                                                Button::new(SharedString::from(format!(
                                                    "status-{}",
                                                    inv_id
                                                )))
                                                .ghost()
                                                .small()
                                                .icon(
                                                    Icon::new(LucideIcon::CircleCheck)
                                                        .text_color(emerald),
                                                )
                                                .tooltip("Mark as Paid")
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.open_record_payment_modal(
                                                            det_paid.clone(),
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                ))
                                            })
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "del-{}",
                                                    inv_id
                                                )))
                                                .ghost()
                                                .small()
                                                .icon(
                                                    Icon::new(LucideIcon::Trash)
                                                        .text_color(cx.theme().danger),
                                                )
                                                .tooltip("Delete Invoice")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.open_delete_modal(
                                                        det_del.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                            ),
                                    )
                            }))
                            .into_any_element()
                    })
            }),
            )
    }
}
