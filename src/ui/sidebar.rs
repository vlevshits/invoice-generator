use crate::state::ActiveView;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone)]
pub enum AppEvent {
    Navigate(ActiveView),
    CreateInvoice,
    EditInvoice(crate::models::InvoiceWithDetails),
    ToggleTheme,
}

pub fn render_sidebar<V: Render + EventEmitter<AppEvent>>(
    current_view: ActiveView,
    is_dark: bool,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let nav_items: [(ActiveView, &str, LucideIcon); 4] = [
        (ActiveView::Ledger, "Invoices Ledger", LucideIcon::FileText),
        (
            ActiveView::Counterparties,
            "Counterparties",
            LucideIcon::Users,
        ),
        (
            ActiveView::Templates,
            "Templates & Designs",
            LucideIcon::LayoutTemplate,
        ),
        (
            ActiveView::Settings,
            "Settings & Bank Accounts",
            LucideIcon::Settings,
        ),
    ];

    let emerald = gpui::rgb(0x10b981);

    v_flex()
        .w(px(256.))
        .h_full()
        .flex_shrink_0()
        .border_r_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .p_4()
        .child(
            v_flex()
                .gap_5()
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .px_1()
                        .pt_1()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2p5()
                                .child(
                                    img("app/icon.png")
                                        .size(px(34.))
                                        .rounded_lg()
                                        .border_1()
                                        .border_color(emerald.opacity(0.3)),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_bold()
                                        .text_color(cx.theme().foreground)
                                        .child("Invoice Generator"),
                                ),
                        )
                        .child(
                            Button::new("toggle-theme-btn")
                                .ghost()
                                .small()
                                .icon(Icon::new(if is_dark {
                                    LucideIcon::Sun
                                } else {
                                    LucideIcon::Moon
                                }))
                                .tooltip(if is_dark {
                                    "Switch to Light Theme"
                                } else {
                                    "Switch to Dark Theme"
                                })
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.emit(AppEvent::ToggleTheme);
                                })),
                        ),
                )
                .child(
                    Button::new("sidebar-new-invoice")
                        .primary()
                        .w_full()
                        .icon(Icon::new(LucideIcon::CirclePlus))
                        .label("New Invoice")
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(AppEvent::CreateInvoice);
                        })),
                )
                .child(
                    v_flex().gap_1().children(nav_items.into_iter().map(
                        |(view, label, icon)| {
                            let is_active = current_view == view;
                            h_flex()
                                .id(SharedString::from(format!("nav-{:?}", view)))
                                .w_full()
                                .px_3()
                                .py_2()
                                .gap_2p5()
                                .items_center()
                                .rounded_md()
                                .cursor_pointer()
                                .when(is_active, |this| {
                                    this.bg(cx.theme().primary.opacity(0.14))
                                        .border_l_2()
                                        .border_color(cx.theme().primary)
                                        .text_color(cx.theme().primary)
                                        .font_semibold()
                                })
                                .when(!is_active, |this| {
                                    this.text_color(cx.theme().muted_foreground)
                                        .hover(|s| {
                                            s.bg(cx.theme().accent)
                                                .text_color(cx.theme().foreground)
                                        })
                                })
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(AppEvent::Navigate(view));
                                }))
                                .child(Icon::new(icon).small())
                                .child(div().text_xs().child(label))
                        },
                    )),
                ),
        )
}
