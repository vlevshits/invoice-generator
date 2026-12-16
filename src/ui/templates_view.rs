use crate::models::{BankAccount, Counterparty, InvoiceItemPayload, InvoicePayload, InvoiceTemplate, Profile};
use crate::state::AppShared;
use crate::templates;
use crate::typst;
use crate::ui::components::{
    LanguageCodeDelegate, card, create_language_combobox, glass_border_color, glass_card_shadows,
    glass_pill_shadows, glass_surface_gradient, is_glass_enabled, parse_hex_color,
    pill_badge, preview_canvas_bg, section_heading, style_dialog, sync_language_combobox,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    combobox::{Combobox, ComboboxState},
    dialog::DialogFooter,
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    notification::Notification,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use std::time::Duration;

pub struct TemplatesView {
    shared: AppShared,
    profile: Option<Profile>,
    bank_accounts: Vec<BankAccount>,
    counterparties: Vec<Counterparty>,
    custom_templates: Vec<InvoiceTemplate>,
    selected_template: InvoiceTemplate,
    name_input: Entity<InputState>,
    description_input: Entity<InputState>,
    language_combobox: Entity<ComboboxState<LanguageCodeDelegate>>,
    markup_input: Entity<TextareaState>,
    preview_pages: Vec<Arc<Image>>,
    preview_error: Option<String>,
    is_compiling: bool,
    preview_generation: u64,
    suppress_change_event: bool,
    _subscriptions: Vec<Subscription>,
}

impl TemplatesView {
    pub fn new(shared: AppShared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial = templates::builtin_templates().remove(0);
        let name_input = cx.new(|cx| InputState::new(window, cx).default_value(initial.name.clone()));
        let description_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Template description...")
                .default_value(initial.description.clone())
        });
        let language_combobox = create_language_combobox(
            shared.db.get_all_language_codes(),
            Some(&initial.language_code()),
            window,
            cx,
        );
        let markup_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(16)
                .default_value(initial.typst_markup.clone())
        });

        let sub_markup = cx.subscribe_in(&markup_input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) && !this.suppress_change_event {
                this.schedule_preview_compile(window, cx);
            }
        });
        let sub_name = cx.subscribe(&name_input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && !this.suppress_change_event {
                cx.notify();
            }
        });

        let mut view = Self {
            shared,
            profile: None,
            bank_accounts: Vec::new(),
            counterparties: Vec::new(),
            custom_templates: Vec::new(),
            selected_template: initial,
            name_input,
            description_input,
            language_combobox,
            markup_input,
            preview_pages: Vec::new(),
            preview_error: None,
            is_compiling: false,
            preview_generation: 0,
            suppress_change_event: false,
            _subscriptions: vec![sub_markup, sub_name],
        };
        view.reload(window, cx);
        view
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.profile = self.shared.db.get_profile().ok().flatten();
        self.bank_accounts = self.shared.db.get_bank_accounts().unwrap_or_default();
        self.counterparties = self.shared.db.get_counterparties().unwrap_or_default();
        self.custom_templates = self.shared.db.get_custom_templates().unwrap_or_default();

        let all = templates::all_templates(&self.custom_templates);
        if let Some(active_markup) = self
            .profile
            .as_ref()
            .and_then(|p| p.custom_typst_template.as_deref())
            .filter(|s| !s.trim().is_empty())
        {
            if let Some(matched) = templates::find_template_by_markup(active_markup, &all) {
                self.select_template(matched.clone(), window, cx);
                return;
            }
            let active_custom = InvoiceTemplate {
                id: "active_custom".to_string(),
                language: Some("EN".to_string()),
                name: "Active Custom Template".to_string(),
                description: "User saved custom template".to_string(),
                badge: "Custom".to_string(),
                accent_color: "#6366f1".to_string(),
                typst_markup: active_markup.to_string(),
                is_builtin: false,
            };
            self.select_template(active_custom, window, cx);
            return;
        }

        let current_id = self.selected_template.id.clone();
        if let Some(found) = all.into_iter().find(|t| t.id == current_id) {
            self.select_template(found, window, cx);
        } else {
            self.select_template(templates::builtin_templates().remove(0), window, cx);
        }
    }

    fn select_template(
        &mut self,
        template: InvoiceTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_template = template.clone();
        self.suppress_change_event = true;
        self.name_input
            .update(cx, |s, cx| s.set_value(template.name.clone(), window, cx));
        self.description_input
            .update(cx, |s, cx| s.set_value(template.description.clone(), window, cx));
        sync_language_combobox(
            &self.language_combobox,
            self.shared.db.get_all_language_codes(),
            Some(&template.language_code()),
            window,
            cx,
        );
        self.markup_input
            .update(cx, |s, cx| s.set_value(template.typst_markup.clone(), window, cx));
        self.suppress_change_event = false;
        self.schedule_preview_compile(window, cx);
        cx.notify();
    }

    fn sample_payload(&self, markup: String) -> InvoicePayload {
        let bank = self.bank_accounts.first();
        let cp = self.counterparties.first();
        let p = self.profile.as_ref();

        InvoicePayload {
            seller_name: p
                .map(|x| x.business_name.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Teknos Solutions LLC".to_string()),
            seller_tax_id: p
                .map(|x| x.tax_id.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "987654321".to_string()),
            seller_address: p
                .map(|x| x.legal_address.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "42 Innovation Parkway, Tbilisi, Georgia".to_string()),
            seller_language: p.and_then(|x| x.language.clone()),
            invoice_number: "INV-202612-01".to_string(),
            issue_date: chrono::Local::now().format("%Y-%m-%d").to_string(),
            due_date: Some("2026-12-30".to_string()),
            buyer_name: cp
                .map(|c| c.business_name.clone())
                .unwrap_or_else(|| "Acme Enterprise Corp".to_string()),
            buyer_tax_id: cp
                .map(|c| c.tax_id.clone())
                .unwrap_or_else(|| "123456789".to_string()),
            buyer_director: cp
                .and_then(|c| c.director_name.clone())
                .or_else(|| Some("Johnathan Doe (Director)".to_string())),
            buyer_address: cp
                .map(|c| c.legal_address.clone())
                .unwrap_or_else(|| "100 Technology Plaza, San Francisco, CA".to_string()),
            buyer_language: cp.and_then(|c| c.language.clone()),
            bank_account_label: bank
                .map(|b| b.account_label.clone())
                .unwrap_or_else(|| "Main Corporate Account".to_string()),
            bank_beneficiary: bank
                .map(|b| b.beneficiary_name.clone())
                .unwrap_or_else(|| "Teknos Solutions LLC".to_string()),
            bank_name: bank
                .map(|b| b.bank_name.clone())
                .unwrap_or_else(|| "Bank of Georgia".to_string()),
            bank_address: bank.and_then(|b| b.bank_address.clone()),
            bank_iban: bank
                .map(|b| b.iban.clone())
                .unwrap_or_else(|| "GE29BG0000000123456789".to_string()),
            bank_swift: bank
                .map(|b| b.swift_bic.clone())
                .unwrap_or_else(|| "BAGAGE22".to_string()),
            intermediary_bank: bank
                .and_then(|b| b.intermediary_bank_name.clone())
                .or_else(|| Some("Citibank N.A.".to_string())),
            intermediary_swift: bank
                .and_then(|b| b.intermediary_swift.clone())
                .or_else(|| Some("CITIUS33".to_string())),
            currency: p
                .map(|x| x.default_currency.as_str().to_string())
                .unwrap_or_else(|| "USD".to_string()),
            total_amount: 4250.0,
            amount_in_words: "Four thousand two hundred fifty USD".to_string(),
            notes: Some(
                "Payment is due within 15 days of invoice date. Thank you for your business!"
                    .to_string(),
            ),
            custom_typst_template: Some(markup),
            items: vec![
                InvoiceItemPayload {
                    description: "Software Engineering & Architecture Services".to_string(),
                    unit: "Hours".to_string(),
                    unit_price: 125.0,
                    quantity: 30.0,
                    amount: 3750.0,
                },
                InvoiceItemPayload {
                    description: "Cloud Infrastructure & CI/CD Setup".to_string(),
                    unit: "Services".to_string(),
                    unit_price: 500.0,
                    quantity: 1.0,
                    amount: 500.0,
                },
            ],
        }
    }

    fn schedule_preview_compile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let markup = self.markup_input.read(cx).value().to_string();
        if markup.trim().is_empty() {
            return;
        }
        self.preview_generation += 1;
        let generation = self.preview_generation;
        self.is_compiling = true;
        self.preview_error = None;
        let payload = self.sample_payload(markup);
        cx.notify();

        cx.spawn_in(window, async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(320))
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
                    Ok(png_pages) => {
                        this.preview_pages = png_pages
                            .into_iter()
                            .map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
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

    fn create_new_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let new_id = format!("custom_{}", chrono::Utc::now().timestamp_millis());
        let new_tmpl = InvoiceTemplate {
            id: new_id,
            language: Some("EN".to_string()),
            name: format!("Custom Template {}", self.custom_templates.len() + 1),
            description: "Custom user-created invoice template".to_string(),
            badge: "Custom".to_string(),
            accent_color: "#3b82f6".to_string(),
            typst_markup: templates::builtin_templates()[0].typst_markup.clone(),
            is_builtin: false,
        };
        if let Err(err) = self.shared.db.save_custom_template(&new_tmpl) {
            window.push_notification(Notification::error(err), cx);
            return;
        }
        self.custom_templates = self.shared.db.get_custom_templates().unwrap_or_default();
        self.select_template(new_tmpl, window, cx);
    }

    fn duplicate_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let markup = self.markup_input.read(cx).value().to_string();
        let new_id = format!("custom_{}", chrono::Utc::now().timestamp_millis());
        let dup = InvoiceTemplate {
            id: new_id,
            language: self
                .selected_template
                .language
                .clone()
                .or_else(|| Some("EN".to_string())),
            name: format!("{} (Copy)", self.selected_template.name),
            description: self.selected_template.description.clone(),
            badge: "Custom".to_string(),
            accent_color: "#8b5cf6".to_string(),
            typst_markup: markup,
            is_builtin: false,
        };
        if let Err(err) = self.shared.db.save_custom_template(&dup) {
            window.push_notification(Notification::error(err), cx);
            return;
        }
        self.custom_templates = self.shared.db.get_custom_templates().unwrap_or_default();
        self.select_template(dup, window, cx);
    }

    fn save_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_user_custom =
            !self.selected_template.is_builtin && self.selected_template.id != "active_custom";
        if !is_user_custom {
            self.duplicate_current(window, cx);
            window.push_notification(
                Notification::success("Saved as a new custom template copy."),
                cx,
            );
            return;
        }

        let name = self.name_input.read(cx).value().trim().to_string();
        let desc = self.description_input.read(cx).value().trim().to_string();
        let markup = self.markup_input.read(cx).value().to_string();
        let lang = self
            .language_combobox
            .read(cx)
            .selected_value()
            .unwrap_or_else(|| "EN".to_string());
        let mut updated = self.selected_template.clone();
        if !name.is_empty() {
            updated.name = name;
        }
        updated.description = desc;
        updated.language = Some(lang);
        updated.typst_markup = markup;

        if let Err(err) = self.shared.db.save_custom_template(&updated) {
            window.push_notification(Notification::error(err), cx);
            return;
        }
        self.custom_templates = self.shared.db.get_custom_templates().unwrap_or_default();
        self.selected_template = updated.clone();
        sync_language_combobox(
            &self.language_combobox,
            self.shared.db.get_all_language_codes(),
            Some(&updated.language_code()),
            window,
            cx,
        );
        cx.notify();
        window.push_notification(
            Notification::success(format!("Custom template \"{}\" saved!", updated.name)),
            cx,
        );
    }

    fn set_active_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let markup = self.markup_input.read(cx).value().to_string();
        let mut p = self.profile.clone().unwrap_or(Profile {
            is_default: true,
            ..Default::default()
        });
        p.custom_typst_template = Some(markup);
        if let Err(err) = self.shared.db.save_profile(&p) {
            window.push_notification(Notification::error(err), cx);
            return;
        }
        self.profile = self.shared.db.get_profile().ok().flatten();
        cx.notify();
        let name = self.name_input.read(cx).value().to_string();
        window.push_notification(
            Notification::success(format!(
                "Template \"{}\" set as default for new invoices!",
                name
            )),
            cx,
        );
    }

    fn confirm_delete_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.selected_template.clone();
        if target.is_builtin || target.id == "active_custom" {
            return;
        }
        let view_handle = cx.entity().clone();
        let shared = self.shared.clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let view_del = view_handle.clone();
            let shared_del = shared.clone();
            let target_id = target.id.clone();
            let target_name = target.name.clone();
            style_dialog(dialog, cx)
                .title("Delete Custom Template")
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
                        .child(div().flex_1().min_w_0().text_sm().child(format!(
                            "Are you sure you want to delete custom template \"{}\"? This action cannot be undone.",
                            target_name
                        ))),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-del-tmpl")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("confirm-del-tmpl")
                                .danger()
                                .label("Delete")
                                .on_click(move |_, window, cx| {
                                    let _ = shared_del.db.delete_custom_template(&target_id);
                                    window.close_dialog(cx);
                                    view_del.update(cx, |this, cx| {
                                        this.custom_templates =
                                            this.shared.db.get_custom_templates().unwrap_or_default();
                                        let std_tmpl = templates::builtin_templates().remove(0);
                                        this.select_template(std_tmpl, window, cx);
                                    });
                                    window.push_notification(
                                        Notification::success("Custom template deleted."),
                                        cx,
                                    );
                                }),
                        ),
                )
        });
    }
}

impl Render for TemplatesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = templates::all_templates(&self.custom_templates);
        let current_markup = self.markup_input.read(cx).value().to_string();
        let profile_markup = self
            .profile
            .as_ref()
            .and_then(|p| p.custom_typst_template.as_deref());

        let is_active = profile_markup
            .map(|m| m.trim() == current_markup.trim())
            .unwrap_or_else(|| self.selected_template.id == templates::STANDARD_TEMPLATE_ID);

        let is_user_custom =
            !self.selected_template.is_builtin && self.selected_template.id != "active_custom";
        let editing_name = self.name_input.read(cx).value().to_string();
        let emerald = gpui::rgb(0x10b981);

        let is_glass = is_glass_enabled(cx);
        let is_dark = cx.theme().is_dark();

        let content_w = (f32::from(window.viewport_size().width) - 272.0).max(600.0);
        let left_w = (content_w * 0.44).max(340.0);
        let right_w = (content_w - left_w).max(320.0);
        let page_width = (right_w - 88.0).clamp(280.0, 580.0);

        v_flex()
            .size_full()
            .overflow_hidden()
            .child(
                h_flex()
                    .px_6()
                    .pt_6()
                    .pb_4()
                    .gap_4()
                    .border_b_1()
                    .border_color(cx.theme().border.opacity(0.6))
                    .items_center()
                    .justify_between()
                    .flex_shrink_0()
                    .window_control_area(WindowControlArea::Drag)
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
                                            .text_color(cx.theme().primary),
                                    )
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_bold()
                                            .truncate()
                                            .child("Invoice Templates Library"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child("Create, duplicate, edit custom layouts, and preview live Typst PDF output."),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .child(
                                Button::new("new-custom-tmpl")
                                    .small()
                                    .icon(Icon::new(LucideIcon::Plus))
                                    .label("New Custom")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.create_new_custom(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("dup-tmpl")
                                    .small()
                                    .icon(Icon::new(LucideIcon::Copy))
                                    .label("Duplicate")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.duplicate_current(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("set-active-tmpl")
                                    .primary()
                                    .small()
                                    .disabled(is_active)
                                    .icon(Icon::new(LucideIcon::CircleCheck))
                                    .label(if is_active {
                                        "Active Default"
                                    } else {
                                        "Set as Default"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.set_active_default(window, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .w(px(left_w))
                            .min_w(px(340.))
                            .flex_shrink_0()
                            .h_full()
                            .border_r_1()
                            .border_color(cx.theme().border)
                            .overflow_hidden()
                            .child(
                                v_flex()
                                    .w_full()
                                    .p_4()
                                    .gap_4()
                                    .overflow_y_scrollbar()
                            .child(
                                v_flex()
                                    .gap_2p5()
                                    .child(
                                        h_flex()
                                            .gap_1p5()
                                            .items_center()
                                            .child(
                                                Icon::new(LucideIcon::Sparkles)
                                                    .xsmall()
                                                    .text_color(cx.theme().primary),
                                            )
                                            .child(section_heading(
                                                format!("Available Templates ({})", all.len()),
                                                cx,
                                            )),
                                    )
                                    .child(div().grid().grid_cols(2).gap_2p5().w_full().children(
                                        all.into_iter().map(|t| {
                                            let is_sel = self.selected_template.id == t.id;
                                            let is_curr_active = profile_markup
                                                .map(|m| m.trim() == t.typst_markup.trim())
                                                .unwrap_or_else(|| {
                                                    t.id == templates::STANDARD_TEMPLATE_ID
                                                });
                                            let t_click = t.clone();
                                            let dot_color = parse_hex_color(&t.accent_color);

                                            v_flex()
                                                .id(SharedString::from(format!("tmpl-card-{}", t.id)))
                                                .min_w_0()
                                                .overflow_hidden()
                                                .p_3()
                                                .rounded_xl()
                                                .border_1()
                                                .cursor_pointer()
                                                .justify_between()
                                                .gap_2()
                                                .when(is_sel && is_glass, |this| {
                                                    this.border_color(cx.theme().primary.opacity(0.65))
                                                        .bg(cx.theme().primary.opacity(0.14))
                                                        .shadow(glass_pill_shadows(cx.theme().primary))
                                                })
                                                .when(is_sel && !is_glass, |this| {
                                                    this.border_color(cx.theme().primary)
                                                        .bg(cx.theme().primary.opacity(0.08))
                                                })
                                                .when(!is_sel && is_glass, |this| {
                                                    this.border_color(glass_border_color(is_dark))
                                                        .bg(glass_surface_gradient(is_dark))
                                                        .shadow(glass_card_shadows(is_dark))
                                                        .hover(|s| s.border_color(cx.theme().primary.opacity(0.5)))
                                                })
                                                .when(!is_sel && !is_glass, |this| {
                                                    this.border_color(cx.theme().border)
                                                        .bg(cx.theme().popover)
                                                        .hover(|s| s.border_color(cx.theme().primary.opacity(0.5)))
                                                })
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.select_template(t_click.clone(), window, cx);
                                                }))
                                                .child(
                                                    v_flex()
                                                        .min_w_0()
                                                        .gap_1()
                                                        .child(
                                                            h_flex()
                                                                .min_w_0()
                                                                .overflow_hidden()
                                                                .gap_1p5()
                                                                .items_center()
                                                                .child(
                                                                    div()
                                                                        .flex_shrink_0()
                                                                        .size(px(8.))
                                                                        .rounded_full()
                                                                        .bg(dot_color),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .text_xs()
                                                                        .font_semibold()
                                                                        .truncate()
                                                                        .child(t.name.clone()),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(cx.theme().muted_foreground)
                                                                .child(t.description.clone()),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .min_w_0()
                                                        .gap_1()
                                                        .pt_1p5()
                                                        .border_t_1()
                                                        .border_color(cx.theme().border.opacity(0.5))
                                                        .items_center()
                                                        .justify_between()
                                                        .child(
                                                            h_flex()
                                                                .min_w_0()
                                                                .gap_1p5()
                                                                .items_center()
                                                                .child(
                                                                    div()
                                                                        .min_w_0()
                                                                        .truncate()
                                                                        .text_xs()
                                                                        .text_color(cx.theme().muted_foreground)
                                                                        .child(t.badge.clone()),
                                                                )
                                                                .child(pill_badge(
                                                                    t.language_code(),
                                                                    cx.theme().primary,
                                                                )),
                                                        )
                                                        .when(is_curr_active, |this| {
                                                            this.child(pill_badge("Default", emerald.into()))
                                                        }),
                                                )
                                        }),
                                    )),
                            )
                            .child(
                                v_flex()
                                    .w_full()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .overflow_hidden()
                                                    .child(if is_user_custom {
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .child(Input::new(&self.name_input).small())
                                                            .into_any_element()
                                                    } else {
                                                        section_heading(
                                                            format!(
                                                                "Source: {}",
                                                                self.selected_template.name
                                                            ),
                                                            cx,
                                                        )
                                                        .min_w_0()
                                                        .truncate()
                                                        .into_any_element()
                                                    })
                                                    .child(if is_user_custom {
                                                        div()
                                                            .w(px(96.))
                                                            .flex_shrink_0()
                                                            .child(
                                                                Combobox::new(&self.language_combobox)
                                                                    .small()
                                                                    .placeholder("Lang")
                                                                    .search_placeholder("Search or add...")
                                                                    .menu_width(px(170.)),
                                                            )
                                                            .into_any_element()
                                                    } else {
                                                        pill_badge(
                                                            self.selected_template.language_code(),
                                                            cx.theme().primary,
                                                        )
                                                        .into_any_element()
                                                    }),
                                            )
                                            .child(
                                                h_flex()
                                                    .flex_shrink_0()
                                                    .gap_1p5()
                                                    .when(is_user_custom, |this| {
                                                        this.child(
                                                            Button::new("del-custom-tmpl")
                                                                .ghost()
                                                                .xsmall()
                                                                .icon(
                                                                    Icon::new(LucideIcon::Trash)
                                                                        .text_color(cx.theme().danger),
                                                                )
                                                                .label("Delete")
                                                                .on_click(cx.listener(|this, _, window, cx| {
                                                                    this.confirm_delete_custom(window, cx);
                                                                })),
                                                        )
                                                    })
                                                    .child(
                                                        Button::new("reset-tmpl")
                                                            .ghost()
                                                            .xsmall()
                                                            .icon(Icon::new(LucideIcon::RotateCcw))
                                                            .on_click(cx.listener(|this, _, window, cx| {
                                                                let tmpl = this.selected_template.clone();
                                                                this.select_template(tmpl, window, cx);
                                                            })),
                                                    )
                                                    .child(
                                                        Button::new("save-custom-tmpl")
                                                            .xsmall()
                                                            .primary()
                                                            .icon(Icon::new(LucideIcon::Save))
                                                            .label(if is_user_custom {
                                                                "Save Changes"
                                                            } else {
                                                                "Save as Copy"
                                                            })
                                                            .on_click(cx.listener(|this, _, window, cx| {
                                                                this.save_changes(window, cx);
                                                            })),
                                                    ),
                                            ),
                                    )
                                    .when(is_user_custom, |this| {
                                        this.child(
                                            div()
                                                .w_full()
                                                .child(Input::new(&self.description_input).small()),
                                        )
                                    })
                                    .when(self.is_compiling, |this| {
                                        this.child(
                                            div()
                                                .text_xs()
                                                .text_color(emerald)
                                                .child("Compiling live preview..."),
                                        )
                                    })
                                    .child(
                                        div()
                                            .w_full()
                                            .min_h(px(300.))
                                            .child(Textarea::new(&self.markup_input).h(px(340.))),
                                    ),
                            ),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .p_5()
                            .gap_3()
                            .bg(if is_glass {
                                Hsla::transparent_black()
                            } else {
                                cx.theme().background
                            })
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(section_heading(
                                        format!("Live PDF Output Preview ({})", editing_name),
                                        cx,
                                    ))
                                    .when(is_active, |this| {
                                        this.child(pill_badge("Active Default", emerald.into()))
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
                                                    .child("Typst Compilation Error"),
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
                                            .child("Rendering live Typst preview..."),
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
                            }),
                    ),
            )
    }
}
