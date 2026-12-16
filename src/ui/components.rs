use crate::models::InvoiceStatus;
use gpui::{BoxShadow, linear_color_stop, linear_gradient};
use gpui_kit::component::{
    ActiveTheme as _, IndexPath, StyledExt as _, Theme, ThemeMode, ThemeToken,
    combobox::ComboboxState,
    dialog::Dialog,
    h_flex,
    searchable_list::{SearchableListDelegate, SearchableListItem},
    select::SelectItem,
    v_flex,
};
use gpui_kit::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug)]
pub struct GlassSettings {
    pub enabled: bool,
}

impl Global for GlassSettings {}

pub fn is_glass_enabled(cx: &App) -> bool {
    cx.try_global::<GlassSettings>()
        .map(|g| g.enabled)
        .unwrap_or(true)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

impl SelectOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

impl SelectItem for SelectOption {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone().into()
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }
}

pub fn apply_app_theme(is_dark: bool, is_glass: bool, window: Option<&mut Window>, cx: &mut App) {
    cx.set_global(GlassSettings { enabled: is_glass });

    if let Some(win) = window {
        #[cfg(target_os = "macos")]
        let appearance = if is_glass {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        };
        #[cfg(target_os = "windows")]
        let appearance = if is_glass {
            WindowBackgroundAppearance::MicaBackdrop
        } else {
            WindowBackgroundAppearance::Opaque
        };
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let appearance = WindowBackgroundAppearance::Opaque;

        win.set_background_appearance(appearance);
    }

    Theme::change(
        if is_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );

    Theme::update(cx, |theme| {
        let emerald = gpui::hsla(160. / 360., 0.84, 0.39, 1.0);
        let emerald_hover = gpui::hsla(160. / 360., 0.84, 0.34, 1.0);
        let emerald_active = gpui::hsla(160. / 360., 0.84, 0.29, 1.0);
        let primary_fg = gpui::hsla(210. / 360., 0.40, 0.98, 1.0);

        let c = &mut theme.colors;
        c.primary = emerald;
        c.button_primary = emerald;
        c.sidebar_primary = emerald;
        c.ring = emerald;
        c.link = emerald;
        c.progress_bar = emerald;
        c.list_active_border = emerald;
        c.table_active_border = emerald;
        c.slider_bar = emerald;

        c.primary_hover = emerald_hover;
        c.button_primary_hover = emerald_hover;
        c.link_hover = emerald_hover;

        c.primary_active = emerald_active;
        c.button_primary_active = emerald_active;
        c.link_active = emerald_active;

        c.primary_foreground = primary_fg;
        c.button_primary_foreground = primary_fg;
        c.sidebar_primary_foreground = primary_fg;
        c.caret = gpui::hsla(160. / 360., 0.84, 0.45, 1.0);

        if is_dark {
            let fg = gpui::hsla(210. / 360., 0.40, 0.98, 1.0);
            let card_bg = if is_glass {
                gpui::hsla(222. / 360., 0.44, 0.11, 0.96)
            } else {
                gpui::hsla(222. / 360., 0.47, 0.11, 1.0)
            };
            let slate_border = if is_glass {
                gpui::hsla(210. / 360., 0.40, 0.98, 0.12)
            } else {
                gpui::hsla(217.2 / 360., 0.326, 0.175, 1.0)
            };
            let slate_muted = if is_glass {
                gpui::hsla(217. / 360., 0.35, 0.20, 0.55)
            } else {
                gpui::hsla(217.2 / 360., 0.326, 0.175, 1.0)
            };
            let slate_hover = if is_glass {
                gpui::hsla(215. / 360., 0.35, 0.90, 0.15)
            } else {
                gpui::hsla(217.2 / 360., 0.326, 0.23, 1.0)
            };
            let slate_active = if is_glass {
                gpui::hsla(215. / 360., 0.35, 0.90, 0.21)
            } else {
                gpui::hsla(217.2 / 360., 0.326, 0.27, 1.0)
            };
            let muted_fg = gpui::hsla(215. / 360., 0.202, 0.651, 1.0);

            c.background = if is_glass {
                gpui::hsla(222. / 360., 0.45, 0.06, 0.52)
            } else {
                gpui::hsla(222. / 360., 0.47, 0.07, 1.0)
            };
            c.overlay = if is_glass {
                gpui::hsla(222. / 360., 0.55, 0.03, 0.62)
            } else {
                gpui::hsla(0.0, 0.0, 0.0, 0.55)
            };
            c.foreground = fg;
            c.sidebar = if is_glass {
                gpui::hsla(222. / 360., 0.42, 0.11, 0.50)
            } else {
                gpui::hsla(222. / 360., 0.47, 0.10, 1.0)
            };
            c.title_bar = if is_glass {
                gpui::hsla(222. / 360., 0.46, 0.07, 0.60)
            } else {
                gpui::hsla(222. / 360., 0.47, 0.09, 1.0)
            };

            c.popover = card_bg;
            c.group_box = card_bg;
            c.list = card_bg;
            c.table = card_bg;

            c.popover_foreground = fg;
            c.group_box_foreground = fg;
            c.sidebar_foreground = fg;
            c.button_foreground = fg;
            c.secondary_foreground = fg;
            c.accent_foreground = fg;
            c.sidebar_accent_foreground = fg;

            c.border = slate_border;
            c.sidebar_border = slate_border;
            c.table_row_border = slate_border;
            c.input = if is_glass {
                gpui::hsla(215. / 360., 0.35, 0.78, 0.16)
            } else {
                gpui::hsla(217.2 / 360., 0.326, 0.22, 1.0)
            };

            c.secondary = slate_muted;
            c.button_secondary = slate_muted;
            c.muted = slate_muted;
            c.accent = slate_muted;
            c.sidebar_accent = slate_muted;
            c.table_head = slate_muted;

            c.button = if is_glass {
                gpui::hsla(215. / 360., 0.35, 0.90, 0.08)
            } else {
                gpui::hsla(222. / 360., 0.47, 0.14, 1.0)
            };
            c.button_hover = slate_hover;
            c.secondary_hover = slate_hover;
            c.button_secondary_hover = slate_hover;
            c.list_hover = slate_hover;
            c.table_hover = slate_hover;

            c.button_active = slate_active;
            c.secondary_active = slate_active;
            c.button_secondary_active = slate_active;

            c.muted_foreground = muted_fg;
            c.table_head_foreground = muted_fg;

            c.selection = gpui::hsla(160. / 360., 0.84, 0.39, 0.28);
            c.list_active = gpui::hsla(160. / 360., 0.84, 0.39, 0.16);
            c.table_active = gpui::hsla(160. / 360., 0.84, 0.39, 0.16);
            c.scrollbar_thumb = gpui::hsla(215. / 360., 0.25, 0.35, 0.72);
            c.scrollbar_thumb_hover = gpui::hsla(160. / 360., 0.65, 0.42, 0.85);
        } else {
            let fg = gpui::hsla(222.2 / 360., 0.84, 0.049, 1.0);
            let sub_fg = gpui::hsla(222.2 / 360., 0.474, 0.112, 1.0);
            let white = if is_glass {
                gpui::hsla(0.0, 0.0, 1.0, 0.96)
            } else {
                gpui::hsla(0.0, 0.0, 1.0, 1.0)
            };
            let slate_border = if is_glass {
                gpui::hsla(220. / 360., 0.25, 0.20, 0.11)
            } else {
                gpui::hsla(214.3 / 360., 0.318, 0.914, 1.0)
            };
            let slate_soft = if is_glass {
                gpui::hsla(210. / 360., 0.35, 0.92, 0.62)
            } else {
                gpui::hsla(210. / 360., 0.40, 0.94, 1.0)
            };
            let slate_hover = if is_glass {
                gpui::hsla(0.0, 0.0, 1.0, 0.90)
            } else {
                gpui::hsla(210. / 360., 0.35, 0.90, 1.0)
            };
            let slate_active = if is_glass {
                gpui::hsla(0.0, 0.0, 1.0, 0.80)
            } else {
                gpui::hsla(210. / 360., 0.35, 0.86, 1.0)
            };
            let muted_fg = gpui::hsla(215.4 / 360., 0.163, 0.469, 1.0);

            c.background = if is_glass {
                gpui::hsla(210. / 360., 0.45, 0.96, 0.56)
            } else {
                gpui::hsla(210. / 360., 0.40, 0.98, 1.0)
            };
            c.overlay = if is_glass {
                gpui::hsla(222. / 360., 0.35, 0.12, 0.32)
            } else {
                gpui::hsla(0.0, 0.0, 0.0, 0.40)
            };
            c.foreground = fg;

            c.sidebar = if is_glass {
                gpui::hsla(0.0, 0.0, 1.0, 0.46)
            } else {
                white
            };
            c.popover = white;
            c.group_box = white;
            c.list = white;
            c.table = white;
            c.button = if is_glass {
                gpui::hsla(0.0, 0.0, 1.0, 0.72)
            } else {
                white
            };
            c.title_bar = if is_glass {
                gpui::hsla(210. / 360., 0.40, 0.98, 0.55)
            } else {
                white
            };

            c.popover_foreground = fg;
            c.group_box_foreground = fg;
            c.sidebar_foreground = fg;
            c.button_foreground = sub_fg;
            c.secondary_foreground = sub_fg;
            c.accent_foreground = sub_fg;
            c.sidebar_accent_foreground = sub_fg;

            c.border = slate_border;
            c.sidebar_border = slate_border;
            c.input = if is_glass {
                gpui::hsla(215. / 360., 0.25, 0.35, 0.16)
            } else {
                slate_border
            };
            c.table_row_border = slate_border;

            c.secondary = slate_soft;
            c.button_secondary = slate_soft;
            c.muted = slate_soft;
            c.accent = slate_soft;
            c.sidebar_accent = slate_soft;
            c.table_head = slate_soft;

            c.button_hover = slate_hover;
            c.secondary_hover = slate_hover;
            c.button_secondary_hover = slate_hover;
            c.list_hover = slate_hover;
            c.table_hover = slate_hover;

            c.button_active = slate_active;
            c.secondary_active = slate_active;
            c.button_secondary_active = slate_active;

            c.muted_foreground = muted_fg;
            c.table_head_foreground = muted_fg;

            c.selection = gpui::hsla(160. / 360., 0.84, 0.39, 0.22);
            c.list_active = gpui::hsla(160. / 360., 0.84, 0.39, 0.14);
            c.table_active = gpui::hsla(160. / 360., 0.84, 0.39, 0.14);
        }
    });

    Theme::update(cx, |theme| {
        if is_glass {
            let emerald = theme.colors.primary;
            let emerald_hover = theme.colors.primary_hover;
            let emerald_active = theme.colors.primary_active;

            theme.tokens.primary = ThemeToken::new(
                emerald,
                linear_gradient(
                    180.,
                    linear_color_stop(gpui::hsla(158. / 360., 0.86, 0.44, 0.96), 0.0),
                    linear_color_stop(gpui::hsla(162. / 360., 0.84, 0.35, 0.96), 1.0),
                ),
            );
            theme.tokens.button_primary = theme.tokens.primary;
            theme.tokens.button_primary_hover = ThemeToken::new(
                emerald_hover,
                linear_gradient(
                    180.,
                    linear_color_stop(gpui::hsla(158. / 360., 0.86, 0.47, 0.98), 0.0),
                    linear_color_stop(gpui::hsla(162. / 360., 0.84, 0.38, 0.98), 1.0),
                ),
            );
            theme.tokens.button_primary_active = ThemeToken::new(
                emerald_active,
                linear_gradient(
                    180.,
                    linear_color_stop(gpui::hsla(158. / 360., 0.86, 0.36, 0.98), 0.0),
                    linear_color_stop(gpui::hsla(162. / 360., 0.84, 0.28, 0.98), 1.0),
                ),
            );
        } else {
            theme.tokens.primary = theme.colors.primary.into();
            theme.tokens.button_primary = theme.colors.button_primary.into();
            theme.tokens.button_primary_hover = theme.colors.button_primary_hover.into();
            theme.tokens.button_primary_active = theme.colors.button_primary_active.into();
        }
    });
}

pub fn glass_surface_gradient(is_dark: bool) -> Background {
    if is_dark {
        linear_gradient(
            180.,
            linear_color_stop(gpui::hsla(222. / 360., 0.40, 0.16, 0.48), 0.0),
            linear_color_stop(gpui::hsla(222. / 360., 0.46, 0.10, 0.40), 1.0),
        )
    } else {
        linear_gradient(
            180.,
            linear_color_stop(gpui::hsla(0.0, 0.0, 1.0, 0.66), 0.0),
            linear_color_stop(gpui::hsla(210. / 360., 0.40, 0.98, 0.50), 1.0),
        )
    }
}

pub fn glass_border_color(is_dark: bool) -> Hsla {
    if is_dark {
        gpui::hsla(210. / 360., 0.40, 0.98, 0.14)
    } else {
        gpui::hsla(0.0, 0.0, 1.0, 0.85)
    }
}

pub fn glass_card_shadows(is_dark: bool) -> Vec<BoxShadow> {
    if is_dark {
        vec![
            BoxShadow {
                color: gpui::hsla(0.0, 0.0, 1.0, 0.18),
                offset: point(px(0.), px(1.)),
                blur_radius: px(1.),
                spread_radius: px(0.),
                inset: true,
            },
            BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.34),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
                inset: false,
            },
        ]
    } else {
        vec![
            BoxShadow {
                color: gpui::hsla(0.0, 0.0, 1.0, 0.92),
                offset: point(px(0.), px(1.)),
                blur_radius: px(1.),
                spread_radius: px(0.),
                inset: true,
            },
            BoxShadow {
                color: gpui::hsla(220. / 360., 0.45, 0.15, 0.09),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
                inset: false,
            },
        ]
    }
}

pub fn glass_pill_shadows(accent: Hsla) -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: gpui::hsla(0.0, 0.0, 1.0, 0.24),
            offset: point(px(0.), px(1.)),
            blur_radius: px(1.),
            spread_radius: px(0.),
            inset: true,
        },
        BoxShadow {
            color: accent.opacity(0.28),
            offset: point(px(0.), px(4.)),
            blur_radius: px(14.),
            spread_radius: px(0.),
            inset: false,
        },
    ]
}

pub fn modal_surface_bg(cx: &App) -> Hsla {
    if is_glass_enabled(cx) {
        if cx.theme().is_dark() {
            gpui::hsla(222. / 360., 0.46, 0.09, 0.97)
        } else {
            gpui::hsla(210. / 360., 0.40, 0.99, 0.97)
        }
    } else {
        cx.theme().background
    }
}

pub fn style_dialog(dialog: Dialog, cx: &App) -> Dialog {
    let styled = dialog.bg(modal_surface_bg(cx));
    if is_glass_enabled(cx) {
        styled
            .rounded_2xl()
            .border_color(glass_border_color(cx.theme().is_dark()))
    } else {
        styled
    }
}

pub fn preview_canvas_bg(cx: &App) -> Hsla {
    if is_glass_enabled(cx) {
        if cx.theme().is_dark() {
            gpui::hsla(222. / 360., 0.48, 0.05, 0.56)
        } else {
            gpui::hsla(214. / 360., 0.32, 0.86, 0.52)
        }
    } else if cx.theme().is_dark() {
        gpui::rgb(0x0b1220).into()
    } else {
        gpui::rgb(0xe2e8f0).into()
    }
}

pub fn card(cx: &App) -> Div {
    if is_glass_enabled(cx) {
        let is_dark = cx.theme().is_dark();
        v_flex()
            .min_w_0()
            .rounded_xl()
            .border_1()
            .border_color(glass_border_color(is_dark))
            .bg(glass_surface_gradient(is_dark))
            .shadow(glass_card_shadows(is_dark))
            .p_4()
            .gap_3()
    } else {
        v_flex()
            .min_w_0()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .p_4()
            .gap_3()
    }
}

pub fn field_label(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .font_medium()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub fn section_heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub fn status_badge(status: InvoiceStatus, cx: &App) -> Div {
    let (bg, border, fg, label) = match status {
        InvoiceStatus::Paid => (
            gpui::hsla(152. / 360., 0.65, 0.38, 0.16),
            gpui::hsla(152. / 360., 0.65, 0.45, 0.4),
            gpui::hsla(152. / 360., 0.72, 0.52, 1.0),
            "PAID",
        ),
        InvoiceStatus::Draft => (
            cx.theme().muted.opacity(0.6),
            cx.theme().border,
            cx.theme().muted_foreground,
            "DRAFT",
        ),
    };

    h_flex()
        .flex_shrink_0()
        .px_2()
        .py_0p5()
        .rounded_full()
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_xs()
        .font_semibold()
        .text_color(fg)
        .child(label)
}

pub fn pill_badge(
    label: impl Into<SharedString>,
    accent: Hsla,
) -> Div {
    h_flex()
        .flex_shrink_0()
        .px_2()
        .py_0p5()
        .rounded_full()
        .border_1()
        .border_color(accent.opacity(0.4))
        .bg(accent.opacity(0.12))
        .text_xs()
        .font_medium()
        .text_color(accent)
        .child(label.into())
}

pub fn parse_hex_color(hex: &str) -> Hsla {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        ) {
            return gpui::rgb(((r as u32) << 16) | ((g as u32) << 8) | (b as u32)).into();
        }
    }
    gpui::rgb(0x10b981).into()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageCodeOption {
    pub code: String,
    pub is_create: bool,
}

impl SearchableListItem for LanguageCodeOption {
    type Value = String;

    fn title(&self) -> SharedString {
        self.code.clone().into()
    }

    fn value(&self) -> &Self::Value {
        &self.code
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.is_create {
            div()
                .font_semibold()
                .text_color(cx.theme().primary)
                .child(format!("+ Add \"{}\"", self.code))
        } else {
            div().child(self.code.clone())
        }
    }
}

#[derive(Clone, Debug)]
pub struct LanguageCodeDelegate {
    all_codes: Vec<String>,
    visible: Vec<LanguageCodeOption>,
}

impl LanguageCodeDelegate {
    pub fn new(codes: Vec<String>) -> Self {
        let mut set = BTreeSet::new();
        set.insert("EN".to_string());
        for c in codes {
            let clean = c.trim().to_uppercase();
            if !clean.is_empty() {
                set.insert(clean);
            }
        }
        let all_codes: Vec<String> = set.into_iter().collect();
        let visible = all_codes
            .iter()
            .cloned()
            .map(|code| LanguageCodeOption {
                code,
                is_create: false,
            })
            .collect();
        Self { all_codes, visible }
    }

    fn rebuild_visible(&mut self, query: &str) {
        let q = query.trim().to_uppercase();
        self.visible = self
            .all_codes
            .iter()
            .filter(|c| q.is_empty() || c.contains(&q))
            .cloned()
            .map(|code| LanguageCodeOption {
                code,
                is_create: false,
            })
            .collect();

        if !q.is_empty() && !self.all_codes.iter().any(|c| c == &q) {
            self.visible.push(LanguageCodeOption {
                code: q,
                is_create: true,
            });
        }
    }
}

impl SearchableListDelegate for LanguageCodeDelegate {
    type Item = LanguageCodeOption;

    fn items_count(&self, _: usize) -> usize {
        self.visible.len()
    }

    fn item(&self, ix: IndexPath) -> Option<&Self::Item> {
        self.visible.get(ix.row)
    }

    fn position<V>(&self, value: &V) -> Option<IndexPath>
    where
        Self::Item: SearchableListItem<Value = V>,
        V: PartialEq,
    {
        self.visible
            .iter()
            .position(|item| item.value() == value)
            .map(|row| IndexPath::default().row(row))
    }

    fn perform_search(&mut self, query: &str, _: &mut Window, _: &mut App) -> Task<()> {
        self.rebuild_visible(query);
        Task::ready(())
    }

    fn on_confirm(&mut self, final_selection: &[(IndexPath, Self::Item)]) {
        let mut added = false;
        for (_, item) in final_selection {
            let clean = item.code.trim().to_uppercase();
            if !clean.is_empty() && !self.all_codes.contains(&clean) {
                self.all_codes.push(clean);
                added = true;
            }
        }
        if added {
            self.all_codes.sort();
            self.all_codes.dedup();
            self.rebuild_visible("");
        }
    }
}

pub fn create_language_combobox(
    mut existing_codes: Vec<String>,
    initial_code: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ComboboxState<LanguageCodeDelegate>> {
    let target = initial_code
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase);
    if let Some(ref code) = target {
        existing_codes.push(code.clone());
    }
    let delegate = LanguageCodeDelegate::new(existing_codes);
    let selected_indices = target
        .as_ref()
        .and_then(|code| delegate.position(code))
        .into_iter()
        .collect();

    cx.new(|cx| ComboboxState::new(delegate, selected_indices, window, cx).searchable(true))
}

pub fn sync_language_combobox(
    state: &Entity<ComboboxState<LanguageCodeDelegate>>,
    mut existing_codes: Vec<String>,
    selected_code: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) {
    let target = selected_code
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase);
    if let Some(ref code) = target {
        existing_codes.push(code.clone());
    }
    let delegate = LanguageCodeDelegate::new(existing_codes);
    state.update(cx, |cb, cx| {
        cb.set_items(delegate, window, cx);
        if let Some(ref code) = target {
            cb.set_selected_values(std::slice::from_ref(code), window, cx);
        } else {
            cb.set_selected_indices(Vec::new(), window, cx);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{IndexPath, LanguageCodeDelegate, SearchableListDelegate};

    #[::core::prelude::v1::test]
    fn language_delegate_filters_and_offers_create_option() {
        let mut delegate = LanguageCodeDelegate::new(vec!["ka".to_string(), "de".to_string()]);
        assert_eq!(delegate.items_count(0), 3); // DE, EN, KA

        delegate.rebuild_visible("fr");
        assert_eq!(delegate.items_count(0), 1);
        let item = delegate.item(IndexPath::default().row(0)).unwrap();
        assert_eq!(item.code, "FR");
        assert!(item.is_create);

        delegate.on_confirm(&[(IndexPath::default().row(0), item.clone())]);
        assert_eq!(delegate.items_count(0), 4);
        assert!(delegate.position(&"FR".to_string()).is_some());
    }
}
