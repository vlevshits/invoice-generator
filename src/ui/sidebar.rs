use crate::state::ActiveView;
use crate::ui::components::{glass_border_color, glass_card_shadows, glass_pill_shadows};
use gpui::{linear_color_stop, linear_gradient};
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
    ToggleGlass,
}

pub fn render_sidebar<V: Render + EventEmitter<AppEvent>>(
    current_view: ActiveView,
    is_dark: bool,
    is_glass: bool,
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

    let panel_bg: Background = if is_glass {
        if is_dark {
            linear_gradient(
                180.,
                linear_color_stop(gpui::hsla(222. / 360., 0.38, 0.16, 0.42), 0.0),
                linear_color_stop(gpui::hsla(222. / 360., 0.44, 0.10, 0.32), 1.0),
            )
        } else {
            linear_gradient(
                180.,
                linear_color_stop(gpui::hsla(0.0, 0.0, 1.0, 0.56), 0.0),
                linear_color_stop(gpui::hsla(210. / 360., 0.45, 0.96, 0.40), 1.0),
            )
        }
    } else {
        cx.theme().sidebar.into()
    };

    let nav_list = v_flex().gap_1p5().children(nav_items.into_iter().map(
        |(view, label, icon)| {
            let is_active = current_view == view;
            h_flex()
                .id(SharedString::from(format!("nav-{:?}", view)))
                .w_full()
                .px_3()
                .py_2()
                .gap_2p5()
                .items_center()
                .rounded_xl()
                .cursor_pointer()
                .when(is_active && is_glass, |this| {
                    this.border_1()
                        .border_color(cx.theme().primary.opacity(0.45))
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(cx.theme().primary.opacity(0.28), 0.0),
                            linear_color_stop(cx.theme().primary.opacity(0.14), 1.0),
                        ))
                        .shadow(glass_pill_shadows(cx.theme().primary))
                        .text_color(if is_dark {
                            gpui::hsla(156. / 360., 0.85, 0.72, 1.0)
                        } else {
                            gpui::hsla(160. / 360., 0.84, 0.28, 1.0)
                        })
                        .font_semibold()
                })
                .when(is_active && !is_glass, |this| {
                    this.bg(cx.theme().primary.opacity(0.14))
                        .border_1()
                        .border_color(cx.theme().primary.opacity(0.4))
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
    ));

    let inner = v_flex()
        .gap_5()
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .px_1()
                .pt_1()
                .child(
                    h_flex()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .child(
                            img("app/icon.png")
                                .flex_shrink_0()
                                .size(px(28.))
                                .rounded_lg()
                                .border_1()
                                .border_color(emerald.opacity(0.35)),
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
                    h_flex()
                        .flex_shrink_0()
                        .gap_0p5()
                        .child(
                            Button::new("toggle-glass-btn")
                                .ghost()
                                .small()
                                .icon(Icon::new(LucideIcon::Sparkles).text_color(if is_glass {
                                    cx.theme().primary
                                } else {
                                    cx.theme().muted_foreground
                                }))
                                .tooltip(if is_glass {
                                    "Switch to Solid Look"
                                } else {
                                    "Enable Liquid Glass"
                                })
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.emit(AppEvent::ToggleGlass);
                                })),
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
        .child(nav_list);

    let outer = v_flex().w(px(272.)).h_full().flex_shrink_0();

    #[cfg(target_os = "macos")]
    let outer = outer.child(
        div()
            .h(px(38.))
            .w_full()
            .flex_shrink_0()
            .window_control_area(WindowControlArea::Drag),
    );

    #[allow(unused_mut)]
    let mut panel = v_flex()
        .flex_1()
        .mx_3()
        .mb_3()
        .p_3p5()
        .rounded_2xl()
        .border_1()
        .when(is_glass, |this| {
            this.border_color(glass_border_color(is_dark))
                .bg(panel_bg)
                .shadow(glass_card_shadows(is_dark))
        })
        .when(!is_glass, |this| {
            this.border_color(cx.theme().border)
                .bg(cx.theme().sidebar)
        })
        .child(inner);
    #[cfg(not(target_os = "macos"))]
    {
        panel = panel.mt_3();
    }
    outer.child(panel)
}
