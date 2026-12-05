//! Load `.gld` UI descriptions and resolve their bindings against Rust state.
//!
//! ```rust
//! use glide_ui::gld::{Document, State, Value, Viewport};
//!
//! let document = Document::parse(r#"Text { text: $message }"#)?;
//! let state = State::from([("message".into(), Value::from("Hello"))]);
//! let root = document.resolve(&state, Viewport::new(640., 480.), None)?;
//! assert_eq!(root.properties()["text"], Value::from("Hello"));
//! # Ok::<(), glide_ui::gld::Diagnostic>(())
//! ```

mod parser;
#[cfg(all(feature = "component", not(target_family = "wasm")))]
mod reload;
mod resolve;
#[cfg(feature = "component")]
mod view;

use parser::{Declaration, Element, Properties};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::{Component, Path, PathBuf},
};

/// Named data supplied by Rust. Bindings read these values without mutating them.
pub type State = BTreeMap<String, Value>;

/// Typed access to a set of `.gld` bindings.
pub trait StateAccess {
    /// Set or replace a binding.
    fn set(&mut self, name: impl Into<String>, value: impl Into<Value>);
    /// Read a text binding, if present with the expected type.
    fn text(&self, name: &str) -> Option<&str>;
    /// Read a number binding, if present with the expected type.
    fn number(&self, name: &str) -> Option<f64>;
    /// Read a boolean binding, if present with the expected type.
    fn boolean(&self, name: &str) -> Option<bool>;
}

impl StateAccess for State {
    fn set(&mut self, name: impl Into<String>, value: impl Into<Value>) {
        self.insert(name.into(), value.into());
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.get(name)?.as_text()
    }

    fn number(&self, name: &str) -> Option<f64> {
        self.get(name)?.as_number()
    }

    fn boolean(&self, name: &str) -> Option<bool> {
        self.get(name)?.as_bool()
    }
}

/// A value shared by Rust, component properties, and `.gld` bindings.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Unicode text.
    Text(String),
    /// A numeric value.
    Number(f64),
    /// A condition or toggle value.
    Bool(bool),
    /// An ordered collection for a `for` block.
    List(Vec<Value>),
    /// Named fields accessed with dot notation.
    Record(State),
}

impl Value {
    /// Borrow the string if this value is text.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Read the value if it is numeric.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    /// Read the value if it is boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::Text(value.into())
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<i32> for Value {
    fn from(value: i32) -> Self {
        Self::Number(value.into())
    }
}

impl From<f32> for Value {
    fn from(value: f32) -> Self {
        Self::Number(value.into())
    }
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(values: Vec<T>) -> Self {
        Self::List(values.into_iter().map(Into::into).collect())
    }
}

impl From<State> for Value {
    fn from(value: State) -> Self {
        Self::Record(value)
    }
}

/// Logical dimensions available as `$viewport.width` and `$viewport.height`.
#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    width: f64,
    height: f64,
}

impl Viewport {
    /// Construct a viewport from its dimensions in logical pixels.
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// A source-located loading, syntax, or binding error.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    source: String,
    line: usize,
    column: usize,
    message: String,
}

impl Diagnostic {
    pub(crate) fn new(
        source: &str,
        line: usize,
        column: usize,
        message: impl Into<String>,
    ) -> Self {
        Self {
            source: source.into(),
            line,
            column,
            message: message.into(),
        }
    }

    /// The source label or path.
    pub fn source_name(&self) -> &str {
        &self.source
    }

    /// The one-based line and Unicode character column.
    pub fn position(&self) -> (usize, usize) {
        (self.line, self.column)
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}:{}: {}",
            self.source, self.line, self.column, self.message
        )
    }
}

impl std::error::Error for Diagnostic {}

#[derive(Clone, Debug)]
struct Definition {
    parameters: Properties,
    element: Element,
}

/// A parsed UI document, with its imports and global definitions loaded.
#[derive(Clone, Debug)]
pub struct Document {
    root: Element,
    components: BTreeMap<String, Definition>,
    styles: BTreeMap<String, Properties>,
    themes: BTreeMap<String, Properties>,
    sources: BTreeSet<PathBuf>,
}

impl Document {
    /// Parse a self-contained document from text.
    pub fn parse(source: &str) -> Result<Self, Diagnostic> {
        Self::embedded("main.gld", &[("main.gld", source)])
    }

    /// Load a filesystem document and its relative imports.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, Diagnostic> {
        Self::from_sources(
            path.as_ref(),
            |path| std::fs::read_to_string(path).map_err(|error| error.to_string()),
            |path| path.canonicalize().map_err(|error| error.to_string()),
        )
    }

    /// Load from named sources, typically included using `include_str!`.
    ///
    /// Imports resolve relative to the importing source. This method does
    /// not access the filesystem.
    pub fn embedded(entry: &str, sources: &[(&str, &str)]) -> Result<Self, Diagnostic> {
        let mut bundle = BTreeMap::new();
        for &(path, source) in sources {
            let path = logical_path(Path::new(path))
                .map_err(|message| Diagnostic::new(path, 1, 1, message))?;
            if bundle.insert(path.clone(), source).is_some() {
                return Err(Diagnostic::new(
                    &path.to_string_lossy(),
                    1,
                    1,
                    "duplicate source",
                ));
            }
        }
        Self::from_sources(
            Path::new(entry),
            |path| {
                bundle
                    .get(path)
                    .map(ToString::to_string)
                    .ok_or_else(|| "source is not embedded".into())
            },
            logical_path,
        )
    }

    /// The entry and imported paths, suitable for installing change watches.
    pub fn sources(&self) -> impl Iterator<Item = &Path> {
        self.sources.iter().map(PathBuf::as_path)
    }

    fn from_sources(
        entry: &Path,
        read: impl Fn(&Path) -> Result<String, String>,
        canonical: impl Fn(&Path) -> Result<PathBuf, String>,
    ) -> Result<Self, Diagnostic> {
        let mut loader = Loader {
            read,
            canonical,
            active: Vec::new(),
            sources: BTreeSet::new(),
            components: BTreeMap::new(),
            styles: BTreeMap::new(),
            themes: BTreeMap::new(),
        };
        let root = loader.visit(entry, true)?.ok_or_else(|| {
            Diagnostic::new(&entry.to_string_lossy(), 1, 1, "expected one root element")
        })?;
        Ok(Self {
            root,
            components: loader.components,
            styles: loader.styles,
            themes: loader.themes,
            sources: loader.sources,
        })
    }
}

/// Validate the syntax and imports of a `.gld` file, including import-only files.
///
/// Runtime bindings, custom components, and registered actions are checked by
/// the application, which supplies the state and handlers.
pub fn check_file(path: impl AsRef<Path>) -> Result<(), Diagnostic> {
    let path = path.as_ref();
    Loader {
        read: |path: &Path| std::fs::read_to_string(path).map_err(|error| error.to_string()),
        canonical: |path: &Path| path.canonicalize().map_err(|error| error.to_string()),
        active: Vec::new(),
        sources: BTreeSet::new(),
        components: BTreeMap::new(),
        styles: BTreeMap::new(),
        themes: BTreeMap::new(),
    }
    .visit(path, true)?;
    Ok(())
}

/// Format a document or an import-only source without changing tokens or comments.
pub fn format_source(name: &str, source: &str) -> Result<String, Diagnostic> {
    parser::format(name, source)
}

fn logical_path(path: &Path) -> Result<PathBuf, String> {
    let mut normalized = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir if normalized.pop() => {}
            _ => return Err("embedded paths must stay within the bundle".into()),
        }
    }
    if normalized.as_os_str().is_empty() {
        return Err("expected a source filename".into());
    }
    Ok(normalized)
}

struct Loader<R, C> {
    read: R,
    canonical: C,
    active: Vec<PathBuf>,
    sources: BTreeSet<PathBuf>,
    components: BTreeMap<String, Definition>,
    styles: BTreeMap<String, Properties>,
    themes: BTreeMap<String, Properties>,
}

impl<R, C> Loader<R, C>
where
    R: Fn(&Path) -> Result<String, String>,
    C: Fn(&Path) -> Result<PathBuf, String>,
{
    fn visit(&mut self, requested: &Path, entry: bool) -> Result<Option<Element>, Diagnostic> {
        let path = (self.canonical)(requested)
            .map_err(|message| Diagnostic::new(&requested.to_string_lossy(), 1, 1, message))?;
        let label = path.to_string_lossy();
        let error = |message| Diagnostic::new(&label, 1, 1, message);
        if self.active.contains(&path) {
            return Err(error("import cycle".into()));
        }
        if self.sources.contains(&path) {
            return Ok(None);
        }
        if self.active.len() == 128 {
            return Err(error(
                "import depth exceeds the loader stack limit (128)".into(),
            ));
        }
        self.active.push(path.clone());
        let text = (self.read)(&path).map_err(error)?;
        let mut root = None;
        for declaration in parser::parse(&label, &text)? {
            match declaration {
                Declaration::Import(import) => {
                    let relative = Path::new(&import);
                    if import.is_empty() || relative.has_root() || relative.is_absolute() {
                        return Err(error("expected a relative import path".into()));
                    }
                    let base = path.parent().unwrap_or(Path::new(""));
                    self.visit(&base.join(relative), false)?;
                }
                Declaration::Component(name, parameters, element) => {
                    if self
                        .components
                        .insert(
                            name.clone(),
                            Definition {
                                parameters,
                                element,
                            },
                        )
                        .is_some()
                    {
                        return Err(error(format!("duplicate component '{name}'")));
                    }
                }
                Declaration::Style(name, properties) => {
                    insert_named(&mut self.styles, "style", name, properties, &label)?;
                }
                Declaration::Theme(name, properties) => {
                    insert_named(&mut self.themes, "theme", name, properties, &label)?;
                }
                Declaration::Root(element) if !entry => {
                    return Err(
                        element.error("imported sources declare components, styles, or themes")
                    );
                }
                Declaration::Root(element) => {
                    if root.is_some() {
                        return Err(element.error("expected a single root element"));
                    }
                    root = Some(element);
                }
            }
        }
        self.active.pop();
        self.sources.insert(path);
        Ok(root)
    }
}

fn insert_named(
    entries: &mut BTreeMap<String, Properties>,
    kind: &str,
    name: String,
    properties: Properties,
    source: &str,
) -> Result<(), Diagnostic> {
    if entries.insert(name.clone(), properties).is_some() {
        return Err(Diagnostic::new(
            source,
            1,
            1,
            format!("duplicate {kind} '{name}'"),
        ));
    }
    Ok(())
}

pub use resolve::Resolved;
#[cfg(feature = "component")]
pub use view::{Action, View};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatter_preserves_comments_strings_and_optional_semicolons() {
        let source = "// lead\r\nColumn { padding: 10 // units\r\n if $ok { Text{text:\"// } escaped \\\"\"} } else { Text { text:$name } } }";
        let formatted = format_source("sample.gld", source).unwrap();
        assert_eq!(
            formatted,
            "// lead\nColumn {\n    padding: 10 // units\n    if $ok {\n        Text {\n            text: \"// } escaped \\\"\"\n        }\n    } else {\n        Text {\n            text: $name\n        }\n    }\n}\n"
        );
        assert_eq!(format_source("sample.gld", &formatted).unwrap(), formatted);
        let state = State::from([("ok".into(), true.into())]);
        let resolve = |text: &str| {
            Document::parse(text)
                .unwrap()
                .resolve(&state, Viewport::new(100., 100.), None)
                .unwrap()
        };
        assert_eq!(
            resolve(source).children()[0].properties(),
            resolve(&formatted).children()[0].properties()
        );
    }

    #[test]
    fn resolves_imports_styles_components_and_keyed_reactive_lists() {
        let source = r##"
            import "../pieces.gld"
            theme Slate { foreground: "#ddeeff" }
            Column {
                if $viewport.width < 600 { Text { text: "Compact" } }
                else { Text { text: "Wide" } }
                for item in $items key $item.id {
                    Card { title: $item.title }
                }
            }
        "##;
        let pieces = r#"
            style card { color: $theme.foreground }
            component Card {
                prop title: "Untitled"
                Text { style: "card"; text: $title }
            }
        "#;
        let document = Document::embedded(
            "ui/main.gld",
            &[("ui/main.gld", source), ("pieces.gld", pieces)],
        )
        .unwrap();
        let item = |id: &str, title: &str| {
            Value::Record(State::from([
                ("id".into(), Value::from(id)),
                ("title".into(), Value::from(title)),
            ]))
        };
        let first = item("a", "Alpha");
        let second = item("b", "Beta");
        let mut state = State::from([(
            "items".into(),
            Value::List(vec![first.clone(), second.clone()]),
        )]);
        let compact = document
            .resolve(&state, Viewport::new(480., 300.), Some("Slate"))
            .unwrap();
        assert_eq!(
            compact.children()[0].properties()["text"],
            Value::from("Compact")
        );
        let alpha = &compact.children()[1];
        assert_eq!(alpha.properties()["color"], Value::from("#ddeeff"));
        assert_eq!(alpha.properties()["text"], Value::from("Alpha"));
        state.insert("items".into(), Value::List(vec![second, first]));
        let wide = document
            .resolve(&state, Viewport::new(800., 300.), Some("Slate"))
            .unwrap();
        assert_eq!(wide.children()[0].properties()["text"], Value::from("Wide"));
        assert_eq!(wide.children()[2].key(), alpha.key());
    }

    #[test]
    fn diagnoses_syntax_and_import_errors() {
        let error = Document::parse("Column {\n  Text { text: \"broken }\n}").unwrap_err();
        assert_eq!(error.position(), (2, 16));
        assert!(error.to_string().contains("unterminated string"));
        let sources = [
            ("a.gld", "import \"b.gld\" Column {}"),
            ("b.gld", "import \"a.gld\""),
        ];
        assert!(
            Document::embedded("a.gld", &sources)
                .unwrap_err()
                .to_string()
                .contains("import cycle")
        );
        assert!(Document::parse("Text { text: \"a\" text: \"b\" }").is_err());
    }

    #[test]
    fn rejects_duplicate_list_keys_and_recursive_components() {
        let line = r#"Column { for item in $items key $item { Text { text: $item } } }"#;
        let document = Document::parse(line).unwrap();
        let state = State::from([(
            "items".into(),
            Value::List(vec!["same".into(), "same".into()]),
        )]);
        let viewport = Viewport::new(640., 480.);
        assert!(
            document
                .resolve(&state, viewport, None)
                .unwrap_err()
                .to_string()
                .contains("duplicate list key")
        );
        let document = Document::parse("component Box { Box {} } Box {}").unwrap();
        assert!(
            document
                .resolve(&state, viewport, None)
                .unwrap_err()
                .to_string()
                .contains("recursive component")
        );
    }
}
