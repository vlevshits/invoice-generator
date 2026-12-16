use crate::models::Counterparty;
use crate::state::AppShared;
use crate::ui::components::{card, create_language_combobox, field_label, pill_badge, style_dialog};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    combobox::Combobox,
    dialog::DialogFooter,
    h_flex,
    input::{Input, InputEvent, InputState},
    notification::Notification,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub struct CounterpartiesView {
    shared: AppShared,
    counterparties: Vec<Counterparty>,
    search_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl CounterpartiesView {
    pub fn new(shared: AppShared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search counterparties by name, tax ID, email, or director...")
        });
        let sub = cx.subscribe(&search_input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });

        let mut view = Self {
            shared,
            counterparties: Vec::new(),
            search_input,
            _subscriptions: vec![sub],
        };
        view.reload(cx);
        view
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        match self.shared.db.get_counterparties() {
            Ok(list) => self.counterparties = list,
            Err(err) => log::error!("Failed to load counterparties: {}", err),
        }
        cx.notify();
    }

    fn open_edit_modal(
        &mut self,
        seed: Option<Counterparty>,
        is_edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editing_id = if is_edit {
            seed.as_ref().map(|c| c.id).unwrap_or(0)
        } else {
            0
        };
        let is_duplicate = !is_edit && seed.is_some();

        let name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. Acme Client Corporation")
                .default_value(seed.as_ref().map(|c| c.business_name.clone()).unwrap_or_default())
        });
        let initial_lang = if is_duplicate {
            None
        } else {
            Some(
                seed.as_ref()
                    .map(|c| c.language_code())
                    .unwrap_or_else(|| "EN".to_string()),
            )
        };
        let language_combobox = create_language_combobox(
            self.shared.db.get_all_language_codes(),
            initial_lang.as_deref(),
            window,
            cx,
        );
        let tax_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. 987654321")
                .default_value(seed.as_ref().map(|c| c.tax_id.clone()).unwrap_or_default())
        });
        let director_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. John Smith")
                .default_value(
                    seed.as_ref()
                        .and_then(|c| c.director_name.clone())
                        .unwrap_or_default(),
                )
        });
        let email_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. billing@client.com")
                .default_value(
                    seed.as_ref()
                        .and_then(|c| c.email.clone())
                        .unwrap_or_default(),
                )
        });
        let legal_addr_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. 456 Commercial Way, London, UK")
                .default_value(seed.as_ref().map(|c| c.legal_address.clone()).unwrap_or_default())
        });
        let actual_addr_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Physical address if different")
                .default_value(
                    seed.as_ref()
                        .and_then(|c| c.actual_address.clone())
                        .unwrap_or_default(),
                )
        });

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

            let name_save = name_input.clone();
            let lang_save = language_combobox.clone();
            let tax_save = tax_input.clone();
            let director_save = director_input.clone();
            let email_save = email_input.clone();
            let legal_save = legal_addr_input.clone();
            let actual_save = actual_addr_input.clone();
            let view_save = view_handle.clone();
            let shared_save = shared.clone();

            style_dialog(dialog, cx)
                .title(if is_edit {
                    "Edit Counterparty"
                } else if is_duplicate {
                    "Duplicate Counterparty for Another Language"
                } else {
                    "Add New Counterparty"
                })
                .w(px(540.))
                .child(
                    v_flex()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Enter the client's legal details and language code for invoice signature and tax compliance."),
                        )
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
                            Button::new("cancel-cp")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("save-cp")
                                .primary()
                                .icon(Icon::new(LucideIcon::Check))
                                .label("Save Counterparty")
                                .on_click(move |_, window, cx| {
                                    let bname = name_save.read(cx).value().trim().to_string();
                                    let tax = tax_save.read(cx).value().trim().to_string();
                                    let laddr = legal_save.read(cx).value().trim().to_string();
                                    if bname.is_empty() || tax.is_empty() || laddr.is_empty() {
                                        window.push_notification(
                                            Notification::warning("Please fill in Business Name, Tax ID, and Legal Address."),
                                            cx,
                                        );
                                        return;
                                    }

                                    let lang = lang_save
                                        .read(cx)
                                        .selected_value()
                                        .unwrap_or_else(|| "EN".to_string());
                                    let cp = Counterparty {
                                        id: editing_id,
                                        language: Some(if lang.is_empty() {
                                            "EN".to_string()
                                        } else {
                                            lang
                                        }),
                                        business_name: bname,
                                        tax_id: tax,
                                        director_name: Some(director_save.read(cx).value().trim().to_string())
                                            .filter(|s| !s.is_empty()),
                                        email: Some(email_save.read(cx).value().trim().to_string())
                                            .filter(|s| !s.is_empty()),
                                        legal_address: laddr,
                                        actual_address: Some(actual_save.read(cx).value().trim().to_string())
                                            .filter(|s| !s.is_empty()),
                                        created_at: None,
                                    };

                                    match shared_save.db.save_counterparty(&cp) {
                                        Ok(_) => {
                                            window.close_dialog(cx);
                                            view_save.update(cx, |v, cx| v.reload(cx));
                                            window.push_notification(
                                                Notification::success("Counterparty saved."),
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
        cp: Counterparty,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view_handle = cx.entity().clone();
        let shared = self.shared.clone();
        let cp_id = cp.id;
        let cp_name = cp.business_name.clone();

        window.open_dialog(cx, move |dialog, _, cx| {
            let view_del = view_handle.clone();
            let shared_del = shared.clone();
            let desc = format!(
                "Are you sure you want to delete counterparty \"{}\"? This action cannot be undone.",
                cp_name
            );

            style_dialog(dialog, cx)
                .title("Delete Counterparty")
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
                            Button::new("cancel-del-cp")
                                .label("Cancel")
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("confirm-del-cp")
                                .danger()
                                .label("Delete")
                                .on_click(move |_, window, cx| {
                                    match shared_del.db.delete_counterparty(cp_id) {
                                        Ok(_) => {
                                            window.close_dialog(cx);
                                            view_del.update(cx, |v, cx| v.reload(cx));
                                            window.push_notification(
                                                Notification::success("Counterparty deleted."),
                                                cx,
                                            );
                                        }
                                        Err(err) => {
                                            window.close_dialog(cx);
                                            window.push_notification(
                                                Notification::error(err)
                                                    .title("Cannot Delete Counterparty"),
                                                cx,
                                            );
                                        }
                                    }
                                }),
                        ),
                )
        });
    }
}

impl Render for CounterpartiesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search_input.read(cx).value().trim().to_lowercase();
        let filtered: Vec<Counterparty> = self
            .counterparties
            .iter()
            .filter(|c| {
                if query.is_empty() {
                    return true;
                }
                c.business_name.to_lowercase().contains(&query)
                    || c.tax_id.to_lowercase().contains(&query)
                    || c.language_code().to_lowercase().contains(&query)
                    || c.email
                        .as_deref()
                        .is_some_and(|e| e.to_lowercase().contains(&query))
                    || c.director_name
                        .as_deref()
                        .is_some_and(|d| d.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();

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
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(
                                                Icon::new(LucideIcon::Users)
                                                    .text_color(cx.theme().primary),
                                            )
                                            .child(
                                                div()
                                                    .text_xl()
                                                    .font_bold()
                                                    .child("Counterparties Directory"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("Manage client businesses, tax registration details, and legal addresses."),
                                    ),
                            )
                            .child(
                                Button::new("add-counterparty-btn")
                                    .primary()
                                    .flex_shrink_0()
                                    .icon(Icon::new(LucideIcon::Plus))
                                    .label("Add New Counterparty")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_edit_modal(None, false, window, cx);
                                    })),
                            ),
                    )
            .child(
                card(cx).py_2().child(
                    h_flex()
                        .gap_2p5()
                        .items_center()
                        .child(
                            Icon::new(LucideIcon::Search)
                                .small()
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child(div().flex_1().child(Input::new(&self.search_input).appearance(false))),
                ),
            )
            .child(if filtered.is_empty() {
                card(cx)
                    .py_10()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("No counterparties found."),
                    )
                    .into_any_element()
            } else {
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_4()
                    .children(filtered.into_iter().map(|cp| {
                        let lang = cp.language_code();
                        let cp_dup = cp.clone();
                        let cp_edit = cp.clone();
                        let cp_del = cp.clone();
                        card(cx)
                            .min_w_0()
                            .overflow_hidden()
                            .justify_between()
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .gap_3()
                                    .child(
                                        h_flex()
                                            .min_w_0()
                                            .gap_3()
                                            .items_center()
                                            .child(
                                                h_flex()
                                                    .flex_shrink_0()
                                                    .size(px(36.))
                                                    .rounded_lg()
                                                    .items_center()
                                                    .justify_center()
                                                    .bg(cx.theme().primary.opacity(0.12))
                                                    .text_color(cx.theme().primary)
                                                    .child(Icon::new(LucideIcon::Building2).small()),
                                            )
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_semibold()
                                                            .truncate()
                                                            .child(cp.business_name.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(cx.theme().muted_foreground)
                                                            .child(format!("Tax ID: {}", cp.tax_id)),
                                                    ),
                                            )
                                            .child(pill_badge(lang, cx.theme().primary)),
                                    )
                                    .when_some(cp.director_name.clone(), |this, dir| {
                                        this.child(
                                            v_flex()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(field_label("Director / Rep", cx))
                                                .child(div().text_xs().child(dir)),
                                        )
                                    })
                                    .when_some(cp.email.clone(), |this, email| {
                                        this.child(
                                            v_flex()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(field_label("Email", cx))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .truncate()
                                                        .text_color(cx.theme().primary)
                                                        .child(email),
                                                ),
                                        )
                                    })
                                    .child(
                                        v_flex()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(field_label("Legal Address", cx))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(cp.legal_address.clone()),
                                            ),
                                    )
                                    .when_some(cp.actual_address.clone(), |this, addr| {
                                        this.child(
                                            v_flex()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(field_label("Actual Address", cx))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(addr),
                                                ),
                                        )
                                    }),
                            )
                            .child(
                                h_flex()
                                    .pt_3()
                                    .border_t_1()
                                    .border_color(cx.theme().border)
                                    .justify_end()
                                    .gap_2()
                                    .child(
                                        Button::new(SharedString::from(format!("dup-cp-{}", cp.id)))
                                            .ghost()
                                            .small()
                                            .icon(Icon::new(LucideIcon::Copy))
                                            .tooltip("Duplicate for another language")
                                            .label("Duplicate")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_edit_modal(
                                                    Some(cp_dup.clone()),
                                                    false,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!("edit-cp-{}", cp.id)))
                                            .ghost()
                                            .small()
                                            .icon(
                                                Icon::new(LucideIcon::SquarePen)
                                                    .text_color(cx.theme().primary),
                                            )
                                            .label("Edit")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_edit_modal(
                                                    Some(cp_edit.clone()),
                                                    true,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!("del-cp-{}", cp.id)))
                                            .ghost()
                                            .small()
                                            .icon(
                                                Icon::new(LucideIcon::Trash)
                                                    .text_color(cx.theme().danger),
                                            )
                                            .label("Delete")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_delete_modal(cp_del.clone(), window, cx);
                                            })),
                                    ),
                            )
                    }))
                    .into_any_element()
            }),
            )
    }
}
