use super::{
    Diagnostic, Document, State, Value, Viewport,
    parser::{Element, Expression, Node, Properties},
};
use std::{borrow::Cow, collections::BTreeSet};

/// A concrete UI node after applying component properties and bindings.
#[derive(Clone, Debug)]
pub struct Resolved {
    kind: String,
    key: String,
    pub(super) properties: State,
    pub(super) children: Vec<Self>,
    #[cfg(feature = "component")]
    location: (String, usize, usize),
}

impl Resolved {
    /// The concrete element type.
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// Identity within the parent, independent of the position of a keyed list item.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Evaluated properties, including inherited style defaults.
    pub fn properties(&self) -> &State {
        &self.properties
    }

    /// Evaluated children, in display order.
    pub fn children(&self) -> &[Self] {
        &self.children
    }

    #[cfg(feature = "component")]
    pub(super) fn error(&self, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(&self.location.0, self.location.1, self.location.2, message)
    }
}

impl Document {
    /// Resolve a fresh tree against Rust state, viewport dimensions, and an optional theme.
    ///
    /// Bindings are evaluated against the supplied snapshot. A failed resolution
    /// leaves both the document and the state untouched.
    pub fn resolve(
        &self,
        state: &State,
        viewport: Viewport,
        theme: Option<&str>,
    ) -> Result<Resolved, Diagnostic> {
        let mut system = State::from([(
            "viewport".into(),
            Value::Record(State::from([
                ("width".into(), Value::Number(viewport.width)),
                ("height".into(), Value::Number(viewport.height)),
            ])),
        )]);
        let environment = Scope::state(None, state);
        if let Some(name) = theme {
            let properties = self
                .themes
                .get(name)
                .ok_or_else(|| self.root.error(format!("unknown theme '{name}'")))?;
            let viewport_scope = Scope::state(Some(&environment), &system);
            let values = evaluate(properties, &viewport_scope, &self.root)?;
            system.insert("theme".into(), Value::Record(values));
        }
        let scope = Scope::state(Some(&environment), &system);
        Resolver {
            document: self,
            active: Vec::new(),
        }
        .element(&self.root, &scope, "root".into(), 0)
    }
}

struct Scope<'a> {
    parent: Option<&'a Self>,
    bindings: Bindings<'a>,
}

enum Bindings<'a> {
    State(&'a State),
    Item(&'a str, &'a Value),
}

impl<'a> Scope<'a> {
    fn state(parent: Option<&'a Self>, state: &'a State) -> Self {
        Self {
            parent,
            bindings: Bindings::State(state),
        }
    }

    fn lookup(&self, name: &str) -> Option<&Value> {
        let here = match self.bindings {
            Bindings::State(entries) => entries.get(name),
            Bindings::Item(binding, item) => (name == binding).then_some(item),
        };
        here.or_else(|| self.parent?.lookup(name))
    }
}

fn evaluate(
    properties: &Properties,
    scope: &Scope<'_>,
    location: &Element,
) -> Result<State, Diagnostic> {
    properties
        .iter()
        .map(|(name, expression)| {
            Ok((
                name.clone(),
                value(expression, scope, location)?.into_owned(),
            ))
        })
        .collect()
}

fn value<'a>(
    expression: &'a Expression,
    scope: &'a Scope<'_>,
    location: &Element,
) -> Result<Cow<'a, Value>, Diagnostic> {
    match expression {
        Expression::Literal(value) => Ok(Cow::Borrowed(value)),
        Expression::Binding(path) => {
            let mut result = scope.lookup(&path[0]);
            for name in &path[1..] {
                result = match result {
                    Some(Value::Record(fields)) => fields.get(name),
                    _ => None,
                };
            }
            result
                .map(Cow::Borrowed)
                .ok_or_else(|| location.error(format!("unknown binding '${}'", path.join("."))))
        }
        Expression::Less(left, right) => {
            let left = value(left, scope, location)?;
            let right = value(right, scope, location)?;
            let (Value::Number(left), Value::Number(right)) = (left.as_ref(), right.as_ref())
            else {
                return Err(location.error("'<' requires two numbers"));
            };
            Ok(Cow::Owned(Value::Bool(left < right)))
        }
    }
}

struct Resolver<'a> {
    document: &'a Document,
    active: Vec<&'a str>,
}

impl<'a> Resolver<'a> {
    fn element(
        &mut self,
        element: &'a Element,
        scope: &Scope<'_>,
        key: String,
        depth: usize,
    ) -> Result<Resolved, Diagnostic> {
        check_depth(element, depth)?;
        if let Some(definition) = self.document.components.get(&element.kind) {
            if self.active.contains(&element.kind.as_str()) {
                return Err(element.error(format!("recursive component '{}'", element.kind)));
            }
            if self.active.len() == 128 {
                return Err(
                    element.error("component expansion exceeds the resolver stack limit (128)")
                );
            }
            if !element.children.is_empty() {
                return Err(
                    element.error("component instances take properties rather than child elements")
                );
            }
            for property in element.properties.keys() {
                if !definition.parameters.contains_key(property) {
                    return Err(
                        element.error(format!("unknown property '{property}' on {}", element.kind))
                    );
                }
            }
            let mut parameters = State::new();
            for (name, default) in &definition.parameters {
                let expression = element.properties.get(name).unwrap_or(default);
                parameters.insert(
                    name.clone(),
                    value(expression, scope, element)?.into_owned(),
                );
            }
            let local = Scope::state(Some(scope), &parameters);
            self.active.push(&element.kind);
            let expanded = self.element(&definition.element, &local, key, depth + 1);
            self.active.pop();
            return expanded;
        }

        let mut properties = State::new();
        if let Some(style) = element.properties.get("style") {
            let name = value(style, scope, element)?;
            let Value::Text(name) = name.as_ref() else {
                return Err(element.error("'style' requires a style name as text"));
            };
            let style = self
                .document
                .styles
                .get(name)
                .ok_or_else(|| element.error(format!("unknown style '{name}'")))?;
            for (property, expression) in style {
                if !element.properties.contains_key(property) {
                    properties.insert(
                        property.clone(),
                        value(expression, scope, element)?.into_owned(),
                    );
                }
            }
        }
        for (property, expression) in &element.properties {
            if property != "style" {
                properties.insert(
                    property.clone(),
                    value(expression, scope, element)?.into_owned(),
                );
            }
        }
        let mut children = Vec::new();
        self.children(
            &element.children,
            scope,
            element,
            "",
            &mut children,
            depth + 1,
        )?;
        Ok(Resolved {
            kind: element.kind.clone(),
            key,
            properties,
            children,
            #[cfg(feature = "component")]
            location: (element.source.clone(), element.line, element.column),
        })
    }

    fn children(
        &mut self,
        nodes: &'a [Node],
        scope: &Scope<'_>,
        location: &Element,
        prefix: &str,
        children: &mut Vec<Resolved>,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        check_depth(location, depth)?;
        for (index, node) in nodes.iter().enumerate() {
            let key = format!("{prefix}/{index}");
            match node {
                Node::Element(element) => {
                    children.push(self.element(element, scope, key, depth + 1)?)
                }
                Node::If(expression, then, otherwise) => {
                    let condition = value(expression, scope, location)?;
                    let Value::Bool(condition) = condition.as_ref() else {
                        return Err(location.error("'if' requires a boolean condition"));
                    };
                    let (branch, suffix) = if *condition {
                        (then, 't')
                    } else {
                        (otherwise, 'f')
                    };
                    self.children(
                        branch,
                        scope,
                        location,
                        &format!("{key}/{suffix}"),
                        children,
                        depth + 1,
                    )?;
                }
                Node::For {
                    name,
                    items,
                    key: key_expression,
                    children: body,
                } => {
                    let items = value(items, scope, location)?;
                    let Value::List(items) = items.as_ref() else {
                        return Err(location.error("'for' requires a list"));
                    };
                    let mut keys = BTreeSet::new();
                    for item in items {
                        let local = Scope {
                            parent: Some(scope),
                            bindings: Bindings::Item(name, item),
                        };
                        let identity = match value(key_expression, &local, location)?.as_ref() {
                            Value::Text(text) => format!("s{}:{text}", text.len()),
                            Value::Number(number) if number.is_finite() => format!("n{number}"),
                            _ => {
                                return Err(
                                    location.error("list keys must be text or finite numbers")
                                );
                            }
                        };
                        if !keys.insert(identity.clone()) {
                            return Err(location.error(format!("duplicate list key '{identity}'")));
                        }
                        self.children(
                            body,
                            &local,
                            location,
                            &format!("{key}/{identity}"),
                            children,
                            depth + 1,
                        )?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn check_depth(location: &Element, depth: usize) -> Result<(), Diagnostic> {
    if depth > 256 {
        return Err(location.error("expanded UI nesting exceeds the resolver stack limit (256)"));
    }
    Ok(())
}
