use super::{Action, Resolved, Value, View, flag, label, number, text};
use crate::{
    gpui::{AnyElement, AppContext, Context, Entity, IntoElement, Subscription, Window},
    widgets::{
        input::{Input, InputEvent, InputState},
        slider::{Slider, SliderEvent, SliderState, SliderValue},
    },
};
use std::collections::BTreeMap;

pub(super) type Controls = BTreeMap<String, Control>;

pub(super) struct Control {
    state: ControlState,
    action: Option<String>,
    applied_value: Option<Value>,
    _subscription: Subscription,
}

enum ControlState {
    Input(Entity<InputState>, String),
    Slider(Entity<SliderState>),
}

impl Control {
    pub(super) fn render(
        node: &Resolved,
        path: &str,
        previous: Option<Self>,
        window: &mut Window,
        cx: &mut Context<View>,
    ) -> (Self, AnyElement) {
        let properties = node.properties();
        let action = text(properties, "on-change").map(str::to_owned);
        let disabled = flag(properties, "disabled");
        let mut control = match (node.kind(), previous) {
            (
                "Input",
                Some(
                    control @ Self {
                        state: ControlState::Input(..),
                        ..
                    },
                ),
            )
            | (
                "Slider",
                Some(
                    control @ Self {
                        state: ControlState::Slider(_),
                        ..
                    },
                ),
            ) => control,
            ("Input", _) => Self::input(path, window, cx),
            ("Slider", _) => Self::slider(path, window, cx),
            _ => unreachable!("only stateful controls use the retained control store"),
        };
        control.action = action;
        let requested = properties.get("value");
        let binding_changed = control.applied_value.as_ref() != requested;
        let element = match &mut control.state {
            ControlState::Input(input, current_placeholder) => {
                let placeholder = text(properties, "placeholder").unwrap_or_default();
                let next = text(properties, "value");
                let state = input.read(cx);
                let change_placeholder = current_placeholder != placeholder;
                // A render can occur before the input event reaches the Rust
                // handler. Apply updates from Rust without erasing that edit.
                let change_value =
                    next.filter(|value| binding_changed && state.value().as_ref() != *value);
                if change_placeholder || change_value.is_some() {
                    input.update(cx, |state, cx| {
                        if change_placeholder {
                            placeholder.clone_into(current_placeholder);
                            state.set_placeholder(current_placeholder.clone(), window, cx);
                        }
                        if let Some(value) = change_value {
                            state.set_value(value.to_owned(), window, cx);
                        }
                    });
                }
                Input::new(input)
                    .aria_label(label(properties))
                    .disabled(disabled)
                    .into_any_element()
            }
            ControlState::Slider(slider) => {
                if let Some(value) = number(properties, "value")
                    && binding_changed
                    && slider.read(cx).value() != SliderValue::Single(value)
                {
                    slider.update(cx, |state, cx| state.set_value(value, window, cx));
                }
                Slider::new(slider).disabled(disabled).into_any_element()
            }
        };
        if binding_changed {
            control.applied_value = requested.cloned();
        }
        (control, element)
    }

    fn input(path: &str, window: &mut Window, cx: &mut Context<View>) -> Self {
        let entity = cx.new(|cx| InputState::new(window, cx).placeholder(""));
        let path = path.to_owned();
        let subscription =
            cx.subscribe_in(&entity, window, move |view, input, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = Value::Text(input.read(cx).value().to_string());
                    deliver(view, &path, value, window, cx);
                }
            });
        Self {
            state: ControlState::Input(entity, String::new()),
            action: None,
            applied_value: None,
            _subscription: subscription,
        }
    }

    fn slider(path: &str, window: &Window, cx: &mut Context<View>) -> Self {
        let entity = cx.new(|_| SliderState::new());
        let path = path.to_owned();
        let subscription = cx.subscribe_in(&entity, window, move |view, _, event, window, cx| {
            if let SliderEvent::Change(SliderValue::Single(value)) = event {
                deliver(view, &path, Value::Number(f64::from(*value)), window, cx);
            }
        });
        Self {
            state: ControlState::Slider(entity),
            action: None,
            applied_value: None,
            _subscription: subscription,
        }
    }
}

fn deliver(view: &mut View, path: &str, value: Value, window: &mut Window, cx: &mut Context<View>) {
    let Some(name) = view
        .controls
        .get(path)
        .and_then(|control| control.action.clone())
    else {
        return;
    };
    // Rendering validates the binding before installing this retained control.
    let handler = view.actions[&name].clone();
    handler(
        Action {
            name,
            value: Some(value),
        },
        &mut view.state,
        window,
        cx,
    );
    cx.notify();
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use crate::{
        gld::Document,
        gpui::{Focusable, TestAppContext, test::TestWindowExt},
    };
    use gpui_kit as gpui;

    #[gpui_kit::test]
    fn native_text_entry_updates_the_rust_binding(cx: &mut TestAppContext) {
        let document =
            Document::parse(r#"Input { text: "Name"; value: $name; on-change: "edit" }"#).unwrap();
        let view = View::new(document)
            .with_state("name", "")
            .on("edit", |event, state, _, _| {
                state.insert("name".into(), event.value.unwrap());
            });
        let view = cx.update(|app| {
            crate::initialize(app, crate::ColorMode::Dark);
            let (window, view) =
                crate::open_window_with(Default::default(), app, |_, cx| cx.new(|_| view)).unwrap();
            window
                .update(app, |_, window, app| {
                    window.render_frame(app);
                    let Some(Control {
                        state: ControlState::Input(input, _),
                        ..
                    }) = view.read(app).controls.values().next()
                    else {
                        panic!("input was not mounted");
                    };
                    let input = input.clone();
                    let focus = input.read(app).focus_handle(app);
                    window.focus(&focus, app);
                    window.render_frame(app);
                    window.input("Glide", app);
                    assert_eq!(input.read(app).value().as_ref(), "Glide");
                })
                .unwrap();
            view
        });
        cx.update(|app| {
            assert_eq!(view.read(app).state()["name"], Value::from("Glide"));
        });
    }
}
