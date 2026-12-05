//! Controls and layouts built on the same GPUI types as the fluent element API.
//!
//! Widgets reuse GPUI-CE Kit's implementations. Use their builders for
//! component-specific options, [`crate::gpui::Styled`] where implemented for
//! local styling, and [`crate::theme`] for application-wide colors. Surround
//! widgets with ordinary GPUI elements to compose your own layouts.
//! Use `widgets` with [`crate::open_window_with`] when you need Kit overlay
//! support for dialogs, sheets, and popovers. For long, homogeneous rows,
//! use [`v_virtual_list`]; [`table`] also supports interactive column layouts.
//!
//! ```no_run
//! use glide_ui::prelude::*;
//! use glide_ui::widgets::button::{Button, ButtonVariants};
//!
//! fn toolbar() -> Div {
//!     h_flex().gap_2().child(Button::new("save").primary().label("Save"))
//! }
//! ```
//!
//! [`widget_assets`] provides the marks used by core controls, such as the
//! selected state of a checkbox and the disclosure arrow of a menu. For
//! application-specific icons, pass SVG data directly to [`Icon::data`] or
//! install your own assets with `Application::with_assets`.
//!
//! With Kit 0.3, set `StatefulInteractiveElement::aria_disabled` as well as
//! `Checkbox::disabled` when a checkbox's disabled state must be announced
//! by assistive technology.

use gpui_kit::AssetRegistry;
use std::borrow::Cow;

pub use gpui_kit::component::{
    Disableable, Icon, IconName, IconNamed, IndexPath, Sizable, StyledExt, TitleBar, VirtualList,
    VirtualListScrollHandle, WindowExt, accordion, alert, attachment, avatar, badge, breadcrumb,
    bubble, button, calendar, carousel, chart, checkbox, clipboard, collapsible, color_picker,
    combobox, command, date_picker, description_list, dialog, dock, empty, form, group_box, h_flex,
    h_resizable, h_virtual_list, hover_card, input, kbd, label, link, list, marker, menu, message,
    message_scroller, native_menu, notification, pagination, plot, popover, progress,
    questionnaire, radio, rating, resizable, scroll, searchable_list, select, separator, setting,
    sheet, shimmer, sidebar, skeleton, slider, spinner, status_bar, stepper, switch, tab, table,
    tag, text, time_field, toolbar, tooltip, tree, v_flex, v_resizable, v_virtual_list,
};

macro_rules! mark {
    ($path:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d=""#,
            $path,
            r#""/></svg>"#,
        )
        .as_bytes()
    };
}

const CONTROL_MARKS: &[(&str, &[u8])] = &[
    ("check", mark!("M3 8.5l3 3 7-7")),
    ("chevron-down", mark!("m4 6 4 4 4-4")),
    ("chevron-left", mark!("m10 4-4 4 4 4")),
    ("chevron-right", mark!("m6 4 4 4-4 4")),
    ("chevron-up", mark!("m4 10 4-4 4 4")),
    ("chevrons-up-down", mark!("m5 6 3-3 3 3M5 10l3 3 3-3")),
    ("close", mark!("m4 4 8 8m0-8-8 8")),
    ("ellipsis", mark!("M4 8h.1m3.9 0h.1m3.9 0h.1")),
    ("loader", mark!("M8 2a6 6 0 1 1-6 6")),
    ("minus", mark!("M3 8h10")),
    ("plus", mark!("M3 8h10M8 3v10")),
    (
        "search",
        mark!("M10.5 6.5a4 4 0 1 1-8 0 4 4 0 0 1 8 0zm-.9 3.1 3.9 3.9"),
    ),
    ("window-close", mark!("m4 4 8 8m0-8-8 8")),
    ("window-maximize", mark!("M4 4h8v8H4z")),
    ("window-minimize", mark!("M4 10h8")),
    ("window-restore", mark!("M4 6h6v6H4zM6 4h6v6")),
];

/// Build an asset registry with the built-in geometric control marks.
///
/// The default desktop application installs this registry when widgets are
/// enabled and the legacy `assets` feature is off. For a custom or mobile
/// application, pass it to `Application::with_assets`. Add other assets to
/// the registry before installing it.
pub fn widget_assets() -> AssetRegistry {
    CONTROL_MARKS
        .iter()
        .map(|(name, svg)| (format!("icons/{name}.svg"), Cow::Borrowed(*svg)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "test-support")]
    use gpui_kit as gpui;

    #[test]
    fn core_controls_resolve_their_state_and_action_marks() {
        let assets = widget_assets();
        for icon in [
            IconName::Check,
            IconName::Close,
            IconName::ChevronDown,
            IconName::ChevronRight,
            IconName::WindowClose,
        ] {
            assert!(assets.load(icon.path()).unwrap().starts_with(b"<svg"));
        }
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn common_controls_render_in_one_sdk_window(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::button::ButtonVariants;
        use gpui_kit::test::TestWindowExt;
        use gpui_kit::{
            AppContext, Context, IntoElement, ParentElement, Render, Styled, Window, px,
        };

        struct Controls;

        impl Render for Controls {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                v_flex()
                    .gap_2()
                    .p_4()
                    .child(label::Label::new("Settings"))
                    .child(button::Button::new("save").primary().label("Save"))
                    .child(
                        checkbox::Checkbox::new("remember")
                            .label("Remember")
                            .checked(true),
                    )
                    .child(
                        switch::Switch::new("updates")
                            .label("Updates")
                            .checked(true),
                    )
                    .child(radio::Radio::new("preview").label("Preview").checked(true))
                    .child(progress::Progress::new("progress").value(40.))
                    .child(separator::Separator::horizontal())
                    .child(tag::Tag::primary().child("Beta"))
                    .child(
                        badge::Badge::new()
                            .count(3)
                            .child(gpui_kit::div().size(px(32.))),
                    )
                    .child(spinner::Spinner::new())
            }
        }

        cx.update(|app| {
            crate::initialize(app, crate::ColorMode::Dark);
            let (window, _) =
                crate::open_window_with(Default::default(), app, |_, cx| cx.new(|_| Controls))
                    .unwrap();
            window
                .update(app, |_, window, app| {
                    window.render_frame(app);
                })
                .unwrap();
        });
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn focused_input_receives_typed_text(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt;
        use gpui_kit::{
            AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Render, Styled,
            Window,
        };

        struct Form {
            input: Entity<input::InputState>,
        }

        impl Render for Form {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                v_flex().p_4().child(input::Input::new(&self.input))
            }
        }

        cx.update(|app| {
            crate::initialize(app, crate::ColorMode::Dark);
            let (window, view) = crate::open_window_with(Default::default(), app, |window, cx| {
                let input = cx.new(|cx| input::InputState::new(window, cx));
                cx.new(|_| Form { input })
            })
            .unwrap();
            window
                .update(app, |_, window, app| {
                    let input = view.read(app).input.clone();
                    let focus = input.read(app).focus_handle(app);
                    window.focus(&focus, app);
                    window.render_frame(app);
                    window.input("hello", app);
                    assert_eq!(input.read(app).value().as_ref(), "hello");
                })
                .unwrap();
        });
    }

    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn customized_checkbox_keeps_keyboard_and_accessibility_behavior(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::test::TestWindowExt;
        use gpui_kit::{
            AppContext, Context, IntoElement, ParentElement, Render, StatefulInteractiveElement,
            Styled, Window,
        };

        #[derive(Default)]
        struct Form {
            checked: bool,
        }

        impl Render for Form {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                v_flex()
                    .gap_2()
                    .child(
                        checkbox::Checkbox::new("remember")
                            .label("Remember me")
                            .accessibility_label("Remember this device")
                            .text_color(gpui_kit::rgb(0xaaaaaa))
                            .checked(self.checked)
                            .on_click(cx.listener(|form, checked, _, cx| {
                                form.checked = *checked;
                                cx.notify();
                            })),
                    )
                    .child(
                        checkbox::Checkbox::new("locked")
                            .label("Locked setting")
                            .disabled(true)
                            .aria_disabled(true),
                    )
            }
        }

        cx.update(|app| {
            crate::initialize(app, crate::ColorMode::Dark);
            let (window, view) = crate::open_window_with(Default::default(), app, |_, cx| {
                cx.new(|_| Form::default())
            })
            .unwrap();
            window
                .update(app, |_, window, app| {
                    window.set_a11y_forced(true);
                    window.render_frame(app);
                    let tree = window.a11y_tree().unwrap();
                    assert!(tree.nodes.iter().any(|(_, node)| {
                        node.label() == Some("Remember this device") && node.toggled().is_some()
                    }));
                    assert!(tree.nodes.iter().any(|(_, node)| {
                        node.label() == Some("Locked setting") && node.is_disabled()
                    }));

                    window.focus_next(app);
                    window.press("space", app);
                    assert!(view.read(app).checked);
                })
                .unwrap();
        });
    }
}
