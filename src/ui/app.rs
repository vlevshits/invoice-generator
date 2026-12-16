use crate::state::{ActiveView, AppShared};
use crate::ui::builder_view::InvoiceBuilderView;
use crate::ui::components::apply_app_theme;
use crate::ui::counterparties_view::CounterpartiesView;
use crate::ui::ledger_view::InvoicesLedgerView;
use crate::ui::settings_view::SettingsView;
use crate::ui::sidebar::{AppEvent, render_sidebar};
use crate::ui::templates_view::TemplatesView;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub struct InvoiceApp {
    shared: AppShared,
    current_view: ActiveView,
    is_dark: bool,
    is_glass: bool,
    ledger_view: Entity<InvoicesLedgerView>,
    builder_view: Entity<InvoiceBuilderView>,
    counterparties_view: Entity<CounterpartiesView>,
    templates_view: Entity<TemplatesView>,
    settings_view: Entity<SettingsView>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AppEvent> for InvoiceApp {}

impl InvoiceApp {
    pub fn new(shared: AppShared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let is_dark = shared.is_dark_theme();
        let is_glass = shared.is_glass_enabled();
        apply_app_theme(is_dark, is_glass, Some(window), cx);

        let ledger_view = cx.new(|cx| InvoicesLedgerView::new(shared.clone(), window, cx));
        let builder_view = cx.new(|cx| InvoiceBuilderView::new(shared.clone(), window, cx));
        let counterparties_view = cx.new(|cx| CounterpartiesView::new(shared.clone(), window, cx));
        let templates_view = cx.new(|cx| TemplatesView::new(shared.clone(), window, cx));
        let settings_view = cx.new(|cx| SettingsView::new(shared.clone(), window, cx));

        let app_entity = cx.entity().clone();
        let sub_self = cx.subscribe_in(&app_entity, window, |this, _, event: &AppEvent, window, cx| {
            this.handle_event(event.clone(), window, cx);
        });
        let sub_ledger = cx.subscribe_in(&ledger_view, window, |this, _, event: &AppEvent, window, cx| {
            this.handle_event(event.clone(), window, cx);
        });
        let sub_builder = cx.subscribe_in(&builder_view, window, |this, _, event: &AppEvent, window, cx| {
            this.handle_event(event.clone(), window, cx);
        });
        let sub_settings = cx.subscribe_in(&settings_view, window, |this, _, event: &AppEvent, window, cx| {
            this.handle_event(event.clone(), window, cx);
        });

        Self {
            shared,
            current_view: ActiveView::Ledger,
            is_dark,
            is_glass,
            ledger_view,
            builder_view,
            counterparties_view,
            templates_view,
            settings_view,
            _subscriptions: vec![sub_self, sub_ledger, sub_builder, sub_settings],
        }
    }

    fn handle_event(&mut self, event: AppEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            AppEvent::Navigate(view) => {
                self.current_view = view;
                match view {
                    ActiveView::Ledger => {
                        self.ledger_view.update(cx, |v, cx| v.reload(window, cx));
                    }
                    ActiveView::Counterparties => {
                        self.counterparties_view.update(cx, |v, cx| v.reload(cx));
                    }
                    ActiveView::Templates => {
                        self.templates_view.update(cx, |v, cx| v.reload(window, cx));
                    }
                    ActiveView::Settings => {
                        self.settings_view.update(cx, |v, cx| v.reload(window, cx));
                    }
                    ActiveView::Builder => {}
                }
                cx.notify();
            }
            AppEvent::CreateInvoice => {
                self.builder_view.update(cx, |b, cx| b.load_new(window, cx));
                self.current_view = ActiveView::Builder;
                cx.notify();
            }
            AppEvent::EditInvoice(det) => {
                self.builder_view
                    .update(cx, |b, cx| b.load_invoice(det, window, cx));
                self.current_view = ActiveView::Builder;
                cx.notify();
            }
            AppEvent::ToggleTheme => {
                self.is_dark = !self.is_dark;
                self.shared.set_dark_theme(self.is_dark);
                apply_app_theme(self.is_dark, self.is_glass, Some(window), cx);
                cx.notify();
            }
            AppEvent::ToggleGlass => {
                self.is_glass = !self.is_glass;
                self.shared.set_glass_enabled(self.is_glass);
                apply_app_theme(self.is_dark, self.is_glass, Some(window), cx);
                cx.notify();
            }
        }
    }
}

impl Render for InvoiceApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_content = match self.current_view {
            ActiveView::Ledger => self.ledger_view.clone().into_any_element(),
            ActiveView::Builder => self.builder_view.clone().into_any_element(),
            ActiveView::Counterparties => self.counterparties_view.clone().into_any_element(),
            ActiveView::Templates => self.templates_view.clone().into_any_element(),
            ActiveView::Settings => self.settings_view.clone().into_any_element(),
        };

        h_flex()
            .size_full()
            .text_color(cx.theme().foreground)
            .when(self.current_view != ActiveView::Builder, |this| {
                this.child(render_sidebar(self.current_view, self.is_dark, self.is_glass, cx))
            })
            .child(div().flex_1().min_w_0().h_full().overflow_hidden().child(active_content))
    }
}
