use super::{Diagnostic, Document, Resolved, State, Value, Viewport};
mod catalog;
mod controls;

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
use crate::Glass;
use crate::{
    ActiveTheme,
    gpui::{
        AnyElement, App, Context, Hsla, PinchEvent, SharedString, Window, div, linear_color_stop,
        linear_gradient, prelude::*, px, rgb, rgb_to_hsla, rgba,
    },
    widgets::{Disableable, button::Button, checkbox::Checkbox, progress::Progress},
};
use controls::{Control, Controls};
use std::{collections::BTreeMap, path::Path, rc::Rc, time::Duration};

/// An event sent by a `.gld` control to its registered Rust handler.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// Name used in the control's action property.
    pub name: String,
    /// Value associated with the event, such as a checkbox's new state.
    pub value: Option<Value>,
}

impl Action {
    /// Read a text event payload, such as an input's new contents.
    pub fn text(&self) -> Option<&str> {
        self.value.as_ref()?.as_text()
    }

    /// Read a numeric event payload, such as a slider value.
    pub fn number(&self) -> Option<f64> {
        self.value.as_ref()?.as_number()
    }

    /// Read a boolean event payload, such as a checkbox's new state.
    pub fn boolean(&self) -> Option<bool> {
        self.value.as_ref()?.as_bool()
    }
}

type Handler = Rc<dyn Fn(Action, &mut State, &mut Window, &mut App)>;
type Factory =
    Rc<dyn Fn(&Resolved, Vec<AnyElement>, &mut Window, &mut Context<View>) -> AnyElement>;

/// A native GPUI view backed by a `.gld` document and Rust-owned state.
pub struct View {
    document: Document,
    state: State,
    theme: Option<String>,
    actions: BTreeMap<String, Handler>,
    factories: BTreeMap<String, Factory>,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    effects: BTreeMap<String, crate::effects::SceneEffect>,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    started: std::time::Instant,
    viewport: Option<Viewport>,
    controls: Controls,
    #[cfg(not(target_family = "wasm"))]
    pub(super) watch: Option<crate::gpui::Task<()>>,
}

impl View {
    /// Create a view from a document, initially with empty Rust state.
    pub fn new(document: Document) -> Self {
        Self {
            document,
            state: State::new(),
            theme: None,
            actions: BTreeMap::new(),
            factories: BTreeMap::new(),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            effects: BTreeMap::new(),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            started: std::time::Instant::now(),
            viewport: None,
            controls: Controls::new(),
            #[cfg(not(target_family = "wasm"))]
            watch: None,
        }
    }

    /// Load the document and its imports from disk.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, Diagnostic> {
        Document::load(path).map(Self::new)
    }

    /// Set a value before installing the view in a window.
    pub fn with_state(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.state.insert(name.into(), value.into());
        self
    }

    /// Select the initial theme by its `.gld` name.
    pub fn with_theme(mut self, name: impl Into<String>) -> Self {
        self.theme = Some(name.into());
        self
    }

    /// Register a handler for a named control action.
    ///
    /// The view redraws after this handler returns. Keep mutations on the
    /// UI thread; use an entity update to deliver asynchronous results.
    pub fn on(
        mut self,
        name: impl Into<String>,
        handler: impl Fn(Action, &mut State, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.actions.insert(name.into(), Rc::new(handler));
        self
    }

    /// Register a Rust element factory for a custom `.gld` element type.
    ///
    /// The callback owns the rendered children and can use any native
    /// widget, effect, or canvas. Registering a built-in name replaces its
    /// renderer, so the factory is responsible for interaction and semantics.
    pub fn component(
        mut self,
        name: impl Into<String>,
        factory: impl Fn(&Resolved, Vec<AnyElement>, &mut Window, &mut Context<Self>) -> AnyElement
        + 'static,
    ) -> Self {
        self.factories.insert(name.into(), Rc::new(factory));
        self
    }

    /// Register a custom WGSL effect for `effect: "name"` in the document.
    ///
    /// Effects are available on Linux and FreeBSD, where Glide owns the scene
    /// renderer. Use `effect: "one, two"` to compose effects in order and
    /// `effect-params: "0.5, 2"` to pass up to eight floats.
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub fn effect(mut self, name: impl Into<String>, effect: crate::effects::SceneEffect) -> Self {
        self.effects.insert(name.into(), effect);
        self
    }

    /// Replace or update a registered effect, typically after a hot reload.
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub fn set_effect(
        &mut self,
        name: impl Into<String>,
        effect: crate::effects::SceneEffect,
        cx: &mut Context<Self>,
    ) {
        self.effects.insert(name.into(), effect);
        cx.notify();
    }

    /// Read the current Rust state.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Validate bindings, controls and registered actions at the given viewport.
    pub fn validate_at(&mut self, viewport: Viewport) -> Result<(), Diagnostic> {
        self.resolve(&self.document, viewport)?;
        self.viewport = Some(viewport);
        Ok(())
    }

    /// Update state from Rust and invalidate the rendered view.
    pub fn update_state(&mut self, cx: &mut Context<Self>, update: impl FnOnce(&mut State)) {
        update(&mut self.state);
        cx.notify();
    }

    /// Select a theme or clear the current selection.
    pub fn set_theme(&mut self, theme: Option<String>, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// Send a named action from Rust or a custom component.
    ///
    /// Returns an error when no handler has been registered for `action.name`.
    pub fn dispatch(
        &mut self,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Diagnostic> {
        let handler = self.actions.get(&action.name).ok_or_else(|| {
            Diagnostic::new(
                "<action>",
                1,
                1,
                format!("unknown action '{}'", action.name),
            )
        })?;
        handler(action, &mut self.state, window, cx);
        cx.notify();
        Ok(())
    }

    /// Validate and replace the document while preserving Rust state and callbacks.
    ///
    /// The candidate is checked at the current viewport when the view has
    /// rendered. Before the first render, the next render checks the
    /// document against the actual window size.
    pub fn replace_document(
        &mut self,
        document: Document,
        cx: &mut Context<Self>,
    ) -> Result<(), Diagnostic> {
        if let Some(viewport) = self.viewport {
            self.resolve(&document, viewport)?;
        }
        self.document = document;
        cx.notify();
        Ok(())
    }

    fn resolve(&self, document: &Document, viewport: Viewport) -> Result<Resolved, Diagnostic> {
        let mut root = document.resolve(&self.state, viewport, self.theme.as_deref())?;
        self.prepare(&mut root)?;
        Ok(root)
    }

    fn prepare(&self, node: &mut Resolved) -> Result<(), Diagnostic> {
        if !self.factories.contains_key(node.kind()) {
            if let Some(binding) = control_binding(node.kind())
                && let Some(name) = node.properties.get("bind")
            {
                let Value::Text(name) = name else {
                    return Err(node.error("'bind' requires a Rust state name as text"));
                };
                if node.properties.contains_key(binding) {
                    return Err(node.error(format!("use either 'bind' or '{binding}'")));
                }
                let value = self
                    .state
                    .get(name)
                    .ok_or_else(|| node.error(format!("unknown Rust state '{name}'")))?;
                node.properties.insert(binding.into(), value.clone());
            }
            let properties = node.properties();
            let specific = match node.kind() {
                "Row" | "Column" | "Panel" | "List" | "Scroll" => &["gap", "on-pinch"][..],
                "Glass" => &[
                    "gap",
                    "blur",
                    "on-pinch",
                    "glass",
                    "refraction",
                    "highlight",
                    "thickness",
                    "edge-width",
                    "dispersion",
                    "saturation",
                    "specular",
                    "inner-shadow",
                    "frost",
                    "contrast",
                    "brightness",
                    "adaptive",
                    "light-x",
                    "light-y",
                ][..],
                "Text" => &["text", "font-size"][..],
                "Button" => &["text", "on-click", "value", "disabled"][..],
                "Checkbox" => &["text", "on-change", "checked", "disabled", "bind"][..],
                "Input" => &[
                    "text",
                    "value",
                    "placeholder",
                    "on-change",
                    "disabled",
                    "bind",
                ][..],
                "Slider" => &["value", "on-change", "disabled", "bind"][..],
                "Tabs" => &["items", "selected", "on-change"][..],
                "Menu" => &["text", "items", "on-change", "disabled"][..],
                "Table" => &["text", "columns", "rows"][..],
                "Separator" => &[][..],
                "Progress" => &["value"][..],
                "Spacer" => &[][..],
                kind => return Err(node.error(format!("unknown element '{kind}'"))),
            };
            for (property, value) in properties {
                if !specific.contains(&property.as_str()) && !LAYOUT.contains(&property.as_str()) {
                    return Err(
                        node.error(format!("unknown property '{property}' on {}", node.kind()))
                    );
                }
                let valid = match property.as_str() {
                    "gap" | "padding" | "width" | "height" | "radius" | "font-size" | "blur"
                    | "saturation" | "specular" | "contrast" => {
                        matches!(value, Value::Number(number) if *number >= 0. && (*number as f32).is_finite())
                    }
                    "thickness" => {
                        matches!(value, Value::Number(number) if (0. ..=2.).contains(number))
                    }
                    "edge-width" => {
                        matches!(value, Value::Number(number) if (*number as f32).is_finite() && (*number as f32) > 0.)
                    }
                    "refraction" | "brightness" | "light-x" | "light-y" => {
                        matches!(value, Value::Number(number) if (*number as f32).is_finite())
                    }
                    "highlight" | "inner-shadow" | "frost" | "dispersion" | "adaptive" => {
                        matches!(value, Value::Number(number) if (0. ..= 1.).contains(number))
                    }
                    "glass" => matches!(
                        value,
                        Value::Text(name) if matches!(
                            name.as_str(),
                            "clear" | "frosted" | "thick" | "smoked" | "readable" | "regular"
                        )
                    ),
                    "fade-in-ms" => matches!(
                        value,
                        Value::Number(number) if Duration::try_from_secs_f64(number / 1000.).is_ok()
                    ),
                    "full" | "grow" | "shadow" | "disabled" | "checked" | "spring-opacity" => {
                        matches!(value, Value::Bool(_))
                    }
                    "background" | "color" | "gradient-end" => {
                        matches!(value, Value::Text(text) if color(text).is_some())
                    }
                    "gradient-angle" => {
                        matches!(value, Value::Number(value) if (*value as f32).is_finite())
                    }
                    "text" => matches!(value, Value::Text(_) | Value::Number(_) | Value::Bool(_)),
                    "placeholder" => matches!(value, Value::Text(_)),
                    "effect" => {
                        let Value::Text(names) = value else {
                            return Err(
                                node.error("'effect' requires comma-separated effect names")
                            );
                        };
                        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                        {
                            for name in names.split(',').map(str::trim) {
                                if !self.effects.contains_key(name) {
                                    return Err(
                                        node.error(format!("unknown scene effect '{name}'"))
                                    );
                                }
                            }
                            true
                        }
                        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
                        {
                            return Err(node.error(format!(
                                "scene effect '{names}' requires Glide's Linux or FreeBSD WGPU window renderer; guard it with a platform capability binding"
                            )));
                        }
                    }
                    "effect-params" => {
                        properties.contains_key("effect")
                            && matches!(value, Value::Text(text) if effect_parameters(text).is_some())
                    }
                    "on-click" | "on-change" | "on-pinch" => {
                        let Value::Text(action) = value else {
                            return Err(node.error(format!("'{property}' requires an action name")));
                        };
                        if !self.actions.contains_key(action) {
                            return Err(node.error(format!("unknown action '{action}'")));
                        }
                        true
                    }
                    "value" if matches!(node.kind(), "Progress" | "Slider") => {
                        matches!(value, Value::Number(number) if (0. ..= 100.).contains(number))
                    }
                    "value" if node.kind() == "Input" => matches!(value, Value::Text(_)),
                    "opacity" => {
                        matches!(value, Value::Number(value) if (0. ..= 1.).contains(value))
                    }
                    _ => true,
                };
                if !valid {
                    return Err(
                        node.error(format!("invalid value for '{property}' on {}", node.kind()))
                    );
                }
            }
            if matches!(
                node.kind(),
                "Text"
                    | "Button"
                    | "Checkbox"
                    | "Input"
                    | "Slider"
                    | "Progress"
                    | "Spacer"
                    | "Tabs"
                    | "Menu"
                    | "Table"
                    | "Separator"
            ) && !node.children().is_empty()
            {
                return Err(node.error(format!("{} cannot contain children", node.kind())));
            }
            if matches!(
                node.kind(),
                "Text" | "Button" | "Checkbox" | "Input" | "Menu" | "Table"
            ) && !properties.contains_key("text")
            {
                return Err(node.error(format!("{} requires a 'text' property", node.kind())));
            }
            if node.kind() == "Progress" && !properties.contains_key("value") {
                return Err(node.error("Progress requires a 'value' between 0 and 100"));
            }
            if properties.contains_key("gradient-end")
                && (!properties.contains_key("background") || node.kind() == "Glass")
            {
                return Err(
                    node.error("'gradient-end' requires a background on a non-Glass element")
                );
            }
            if properties.contains_key("gradient-angle") && !properties.contains_key("gradient-end")
            {
                return Err(node.error("'gradient-angle' requires 'gradient-end'"));
            }
            if flag(properties, "spring-opacity") && !properties.contains_key("opacity") {
                return Err(node.error("'spring-opacity' requires an 'opacity' target"));
            }
            catalog::validate(node)?;
        }
        for child in &mut node.children {
            self.prepare(child)?;
        }
        Ok(())
    }

    fn render_node(
        &mut self,
        node: &Resolved,
        parent: &str,
        previous_controls: &mut Controls,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = format!("{parent}{}:{}", node.key().len(), node.key());
        let id = SharedString::from(path.clone());
        let control_id = || SharedString::from(format!("{path}:control"));
        let children: Vec<_> = node
            .children()
            .iter()
            .map(|child| self.render_node(child, &path, previous_controls, window, cx))
            .collect();
        if let Some(factory) = self.factories.get(node.kind()).cloned() {
            return factory(node, children, window, cx);
        }
        let properties = node.properties();
        let body = match node.kind() {
            "Row" => div().flex().flex_row().flex_wrap(),
            "Column" | "Panel" | "List" | "Scroll" => div().flex().flex_col(),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            "Glass" => {
                use crate::effects::{LiquidGlassStyle, SceneLiquidGlass, linear_glass_tint};
                use crate::gpui::canvas;

                let mut style = match text(properties, "glass") {
                    Some("clear") => LiquidGlassStyle::clear(),
                    Some("frosted") => LiquidGlassStyle::frosted(),
                    Some("thick") => LiquidGlassStyle::thick(),
                    Some("smoked") => LiquidGlassStyle::smoked(),
                    Some("readable") => LiquidGlassStyle::readable(),
                    _ => LiquidGlassStyle::default(),
                };
                if let Some(value) = number(properties, "blur") {
                    style.blur = value;
                }
                if let Some(value) = number(properties, "radius") {
                    style.radius = value;
                }
                if let Some(value) = number(properties, "refraction") {
                    style.refraction = value;
                }
                if let Some(value) = number(properties, "highlight") {
                    style.highlight = value;
                }
                if let Some(value) = number(properties, "thickness") {
                    style.thickness = value;
                }
                if let Some(value) = number(properties, "edge-width") {
                    style.edge_width = value;
                }
                if let Some(value) = number(properties, "dispersion") {
                    style.dispersion = value;
                }
                if let Some(value) = number(properties, "saturation") {
                    style.saturation = value;
                }
                if let Some(value) = number(properties, "specular") {
                    style.specular = value;
                }
                if let Some(value) = number(properties, "inner-shadow") {
                    style.inner_shadow = value;
                }
                if let Some(value) = number(properties, "frost") {
                    style.frost = value;
                }
                if let Some(value) = number(properties, "contrast") {
                    style.contrast = value;
                }
                if let Some(value) = number(properties, "brightness") {
                    style.brightness = value;
                }
                if let Some(value) = number(properties, "adaptive") {
                    style.adaptive = value;
                }
                if let Some(value) = number(properties, "light-x") {
                    style.light[0] = value;
                }
                if let Some(value) = number(properties, "light-y") {
                    style.light[1] = value;
                }
                if let Some(tint) = property_color(properties, "background") {
                    style.tint = linear_glass_tint(tint);
                }
                let radius = style.radius;
                let lens = SceneLiquidGlass::new();
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .rounded(px(radius))
                    .shadow_lg()
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                if let Err(error) =
                                    lens.paint(window, bounds, style.scaled(window.scale_factor()))
                                {
                                    crate::effects::report_paint_error("paint .gld Glass", &error);
                                }
                            },
                        )
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .size_full(),
                    )
            }
            #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
            "Glass" => {
                let mut glass = Glass::dark();
                if let Some(blur) = number(properties, "blur") {
                    glass = glass.blur(px(blur));
                }
                if let Some(radius) = number(properties, "radius") {
                    glass = glass.radius(px(radius));
                }
                if let Some(tint) = property_color(properties, "background") {
                    glass = glass.tint(tint);
                }
                glass.build().flex().flex_col()
            }
            "Text" => {
                let mut text = div().child(label(properties));
                if let Some(size) = number(properties, "font-size") {
                    text = text.text_size(px(size));
                }
                text
            }
            "Button" => {
                let mut button = Button::new(control_id())
                    .label(label(properties))
                    .disabled(flag(properties, "disabled"));
                if let Some(name) = text(properties, "on-click") {
                    let action = Action {
                        name: name.into(),
                        value: properties.get("value").cloned(),
                    };
                    let handler = self.actions[name].clone();
                    button = button.on_click(cx.listener(move |view, _, window, cx| {
                        handler(action.clone(), &mut view.state, window, cx);
                        cx.notify();
                    }));
                }
                div().child(button)
            }
            "Checkbox" => {
                let disabled = flag(properties, "disabled");
                let mut checkbox = Checkbox::new(control_id())
                    .label(label(properties))
                    .checked(flag(properties, "checked"))
                    .disabled(disabled)
                    .aria_disabled(disabled);
                let binding = Binding::new(properties);
                if binding.is_connected() {
                    checkbox = checkbox.on_click(cx.listener(move |view, checked, window, cx| {
                        binding.deliver(view, Value::Bool(*checked), window, cx);
                    }));
                }
                div().child(checkbox)
            }
            "Progress" => div().child(
                Progress::new(control_id())
                    .value(number(properties, "value").expect("validated progress value")),
            ),
            "Input" | "Slider" => {
                let previous = previous_controls.remove(&path);
                let (control, element) = Control::render(node, &path, previous, window, cx);
                self.controls.insert(path.clone(), control);
                div().child(element)
            }
            "Tabs" | "Menu" | "Table" | "Separator" => {
                div().child(self.render_catalog(node, control_id(), cx))
            }
            "Spacer" => div(),
            _ => unreachable!("only validated nodes are rendered"),
        };
        let mut body = layout(body, properties, node.kind() != "Glass");
        if let Some(name) = text(properties, "on-pinch") {
            let name = name.to_owned();
            let handler = self.actions[&name].clone();
            body = body.on_pinch(cx.listener(move |view, event: &PinchEvent, window, cx| {
                handler(
                    Action {
                        name: name.clone(),
                        value: Some(Value::Number(event.delta.into())),
                    },
                    &mut view.state,
                    window,
                    cx,
                );
                cx.notify();
            }));
        }
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let effect_paint = {
            text(properties, "effect").map(|names| {
                let effects: Vec<_> = names
                    .split(',')
                    .map(|name| self.effects[name.trim()].clone())
                    .collect();
                let params = text(properties, "effect-params")
                    .and_then(effect_parameters)
                    .unwrap_or_default();
                (effects, params, self.started)
            })
        };
        let mut opacity = 1.;
        if let Some(target) = number(properties, "opacity") {
            opacity = if flag(properties, "spring-opacity") {
                crate::base::spring(
                    SharedString::from(path.clone()),
                    target,
                    cx.theme().motion_tokens().spring_control,
                    window,
                    cx,
                )
                .clamp(0., 1.)
            } else {
                target
            };
            body = body.opacity(opacity);
        }
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        if let Some((effects, params, started)) = effect_paint {
            use crate::effects::EffectInput;
            use crate::gpui::canvas;
            body = body
                .relative()
                .on_mouse_move(cx.listener(|_, _, _, cx| cx.notify()))
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            let mouse = window.mouse_position();
                            let pointer = [
                                f32::from(mouse.x - bounds.origin.x),
                                f32::from(mouse.y - bounds.origin.y),
                            ];
                            let input = EffectInput {
                                time: started.elapsed().as_secs_f32(),
                                pointer,
                                params,
                            };
                            for effect in &effects {
                                if let Err(error) = effect.paint(window, bounds, input) {
                                    crate::effects::report_paint_error(
                                        "paint .gld scene effect",
                                        &error,
                                    );
                                }
                            }
                        },
                    )
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .size_full(),
                );
        }
        let body = body.id(id);
        let body = if node.kind() == "Scroll" {
            let content = div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(px(number(properties, "gap").unwrap_or_default()))
                .children(children);
            body.overflow_y_scroll().child(content)
        } else {
            body.children(children)
        };
        if let Some(Value::Number(milliseconds)) = properties.get("fade-in-ms")
            && *milliseconds > 0.
        {
            return crate::animation::fade_in_with_opacity(
                body,
                SharedString::from(path),
                Duration::from_secs_f64(*milliseconds / 1000.),
                opacity,
            )
            .into_any_element();
        }
        body.into_any_element()
    }
}

fn control_binding(kind: &str) -> Option<&'static str> {
    match kind {
        "Input" | "Slider" => Some("value"),
        "Checkbox" => Some("checked"),
        _ => None,
    }
}

#[derive(Clone, Default)]
struct Binding {
    state: Option<String>,
    action: Option<String>,
}

impl Binding {
    fn new(properties: &State) -> Self {
        Self {
            state: text(properties, "bind").map(str::to_owned),
            action: text(properties, "on-change").map(str::to_owned),
        }
    }

    fn is_connected(&self) -> bool {
        self.state.is_some() || self.action.is_some()
    }

    fn deliver(&self, view: &mut View, value: Value, window: &mut Window, cx: &mut Context<View>) {
        if let Some(name) = &self.state {
            view.state.insert(name.clone(), value.clone());
        }
        if let Some(name) = &self.action {
            let handler = view.actions[name].clone();
            handler(
                Action {
                    name: name.clone(),
                    value: Some(value),
                },
                &mut view.state,
                window,
                cx,
            );
        }
        cx.notify();
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let viewport = Viewport::new(f32::from(size.width).into(), f32::from(size.height).into());
        self.viewport = Some(viewport);
        match self.resolve(&self.document, viewport) {
            Ok(root) => {
                let mut previous_controls = std::mem::take(&mut self.controls);
                self.render_node(&root, "", &mut previous_controls, window, cx)
            }
            Err(error) => div().p(px(16.)).child(error.to_string()).into_any_element(),
        }
    }
}

const LAYOUT: &[&str] = &[
    "padding",
    "width",
    "height",
    "radius",
    "full",
    "grow",
    "shadow",
    "background",
    "color",
    "gradient-end",
    "gradient-angle",
    "fade-in-ms",
    "opacity",
    "spring-opacity",
    "effect",
    "effect-params",
];

fn layout(
    mut body: crate::gpui::Div,
    properties: &State,
    paint_background: bool,
) -> crate::gpui::Div {
    if flag(properties, "full") {
        body = body.size_full();
    }
    if let Some(width) = number(properties, "width") {
        body = body.w(px(width));
    }
    if let Some(height) = number(properties, "height") {
        body = body.h(px(height));
    }
    if let Some(padding) = number(properties, "padding") {
        body = body.p(px(padding));
    }
    if let Some(radius) = number(properties, "radius") {
        body = body.rounded(px(radius));
    }
    if let Some(gap) = number(properties, "gap") {
        body = body.gap(px(gap));
    }
    if flag(properties, "grow") {
        body = body.flex_grow(1.);
    }
    if flag(properties, "shadow") {
        body = body.shadow_md();
    }
    if paint_background && let Some(background) = property_color(properties, "background") {
        body = match property_color(properties, "gradient-end") {
            Some(end) => body.bg(linear_gradient(
                number(properties, "gradient-angle").unwrap_or(90.),
                linear_color_stop(background, 0.),
                linear_color_stop(end, 1.),
            )),
            None => body.bg(background),
        };
    }
    if let Some(color) = property_color(properties, "color") {
        body = body.text_color(color);
    }
    body
}

fn label(properties: &State) -> SharedString {
    match &properties["text"] {
        Value::Text(text) => text.clone().into(),
        Value::Number(number) => number.to_string().into(),
        Value::Bool(flag) => flag.to_string().into(),
        _ => unreachable!("validated label"),
    }
}

fn text<'a>(properties: &'a State, name: &str) -> Option<&'a str> {
    match properties.get(name)? {
        Value::Text(value) => Some(value),
        _ => None,
    }
}

fn number(properties: &State, name: &str) -> Option<f32> {
    match properties.get(name)? {
        Value::Number(value) => Some(*value as f32),
        _ => None,
    }
}

fn effect_parameters(text: &str) -> Option<[f32; 8]> {
    let mut parameters = [0.; 8];
    for (index, value) in text.split(',').enumerate() {
        let value: f32 = value.trim().parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        *parameters.get_mut(index)? = value;
    }
    Some(parameters)
}

fn flag(properties: &State, name: &str) -> bool {
    properties.get(name) == Some(&Value::Bool(true))
}

fn property_color(properties: &State, name: &str) -> Option<Hsla> {
    color(text(properties, name)?)
}

fn color(text: &str) -> Option<Hsla> {
    let text = text.strip_prefix('#')?;
    if !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let hex = u32::from_str_radix(text, 16).ok()?;
    match text.len() {
        6 => Some(rgb_to_hsla(rgb(hex))),
        8 => Some(rgb_to_hsla(rgba(hex))),
        _ => None,
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use crate::gld::StateAccess;
    use crate::gpui::{AppContext, TestAppContext, test::TestWindowExt};
    use gpui_kit as gpui;
    use std::cell::Cell;

    #[gpui_kit::test]
    fn renders_rust_components_and_preserves_state_on_failed_reload(cx: &mut TestAppContext) {
        let document = Document::parse(
            r#"Column {
                Button { text: "Increment"; on-click: "increment" }
                Column {
                    Button { text: "Reset"; on-click: "reset" }
                    CustomLabel { count: $count }
                }
            }"#,
        )
        .unwrap();
        let rendered = Rc::new(Cell::new(None));
        let readout = rendered.clone();
        let ui = crate::app("Regression")
            .document(document)
            .state("count", 0)
            .on("increment", |state| {
                state.set("count", state.number("count").unwrap() + 1.);
            })
            .on("reset", |state| {
                state.set("count", 0);
            })
            .into_view()
            .unwrap()
            .component("CustomLabel", move |node, _, _, _| {
                let Value::Number(count) = node.properties()["count"] else {
                    unreachable!()
                };
                rendered.set(Some(count));
                div().child(count.to_string()).into_any_element()
            });
        cx.update(|app| {
            crate::initialize(app, crate::ColorMode::Dark);
            let (window, view) =
                crate::open_window_with(Default::default(), app, |_, cx| cx.new(|_| ui)).unwrap();
            window
                .update(app, |_, window, app| {
                    window.render_frame(app);
                    assert_eq!(readout.get(), Some(0.));
                    window.click("4:root2:/0:control", app);
                    view.update(app, |view, cx| {
                        let invalid = Document::parse("Unknown {}").unwrap();
                        assert!(view.replace_document(invalid, cx).is_err());
                    });
                    window.render_frame(app);
                    assert_eq!(readout.get(), Some(1.));
                    window.click("4:root2:/12:/0:control", app);
                    window.render_frame(app);
                    assert_eq!(readout.get(), Some(0.));
                })
                .unwrap();
        });
    }

    #[gpui_kit::test]
    fn catalog_exposes_native_table_and_menu_accessibility(cx: &mut TestAppContext) {
        let document = Document::parse(
            r#"Column {
                Tabs { items: $labels; selected: 0 }
                Menu { text: "Actions"; items: $labels }
                Table { text: "Inventory"; columns: $labels; rows: $rows }
            }"#,
        )
        .unwrap();
        let view = View::new(document)
            .with_state("labels", Value::List(vec!["Name".into(), "Count".into()]))
            .with_state(
                "rows",
                Value::List(vec![Value::List(vec!["Glide".into(), 1.0.into()])]),
            );
        cx.update(|app| {
            crate::initialize(app, crate::ColorMode::Dark);
            let (window, _) =
                crate::open_window_with(Default::default(), app, |_, cx| cx.new(|_| view)).unwrap();
            window
                .update(app, |_, window, app| {
                    window.set_a11y_forced(true);
                    window.render_frame(app);
                    let tree = window.a11y_tree().expect("native accessibility tree");
                    for label in ["Actions", "Inventory", "Name"] {
                        assert!(
                            tree.nodes
                                .iter()
                                .any(|(_, node)| node.label() == Some(label)),
                            "missing accessible label {label}"
                        );
                    }
                })
                .unwrap();
        });
    }

    #[gpui_kit::test]
    fn forwards_pinch_delta_to_rust(cx: &mut TestAppContext) {
        use crate::gpui::{InputEvent, TouchPhase, point};

        let document = Document::parse(r#"Panel { full: true; on-pinch: "zoom" }"#).unwrap();
        let view = View::new(document)
            .with_state("delta", 0.)
            .on("zoom", |event, state, _, _| {
                state.insert("delta".into(), event.value.expect("pinch delta"));
            });
        cx.update(|app| {
            crate::initialize(app, crate::ColorMode::Dark);
            let (window, view) =
                crate::open_window_with(Default::default(), app, |_, cx| cx.new(|_| view)).unwrap();
            window
                .update(app, |_, window, app| {
                    window.render_frame(app);
                    window.dispatch_event(
                        PinchEvent {
                            position: point(px(50.), px(50.)),
                            delta: 0.25,
                            phase: TouchPhase::Moved,
                            ..Default::default()
                        }
                        .to_platform_input(),
                        app,
                    );
                    assert_eq!(view.read(app).state()["delta"], Value::Number(0.25));
                })
                .unwrap();
        });
    }
}
