use super::{Diagnostic, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) enum Expression {
    Literal(Value),
    Binding(Vec<String>),
    Less(Box<Self>, Box<Self>),
}

pub(super) type Properties = BTreeMap<String, Expression>;

#[derive(Clone, Debug)]
pub(super) struct Element {
    pub kind: String,
    pub source: String,
    pub line: usize,
    pub column: usize,
    pub properties: Properties,
    pub children: Vec<Node>,
}

impl Element {
    pub fn error(&self, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(&self.source, self.line, self.column, message)
    }
}

#[derive(Clone, Debug)]
pub(super) enum Node {
    Element(Element),
    If(Expression, Vec<Node>, Vec<Node>),
    For {
        name: String,
        items: Expression,
        key: Expression,
        children: Vec<Node>,
    },
}

pub(super) enum Declaration {
    Import(String),
    Component(String, Properties, Element),
    Style(String, Properties),
    Theme(String, Properties),
    Root(Element),
}

#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    String(String),
    Number(f64),
    Symbol(char),
    End,
}

struct Parser<'a> {
    name: &'a str,
    source: &'a str,
    offset: usize,
    start: usize,
    lines: Vec<usize>,
    next: Token,
    statements: Option<Vec<usize>>,
}

fn parser<'a>(name: &'a str, source: &'a str) -> Parser<'a> {
    Parser {
        name,
        source,
        offset: 0,
        start: 0,
        lines: std::iter::once(0)
            .chain(source.match_indices('\n').map(|(index, _)| index + 1))
            .collect(),
        next: Token::End,
        statements: None,
    }
}

pub(super) fn parse(name: &str, source: &str) -> Result<Vec<Declaration>, Diagnostic> {
    declarations(&mut parser(name, source))
}

fn declarations(parser: &mut Parser<'_>) -> Result<Vec<Declaration>, Diagnostic> {
    parser.advance()?;
    let mut declarations = Vec::new();
    while parser.next != Token::End {
        parser.statement();
        let (line, column) = parser.position();
        let word = parser.word()?;
        declarations.push(match word.as_str() {
            "import" => {
                let Token::String(path) = &parser.next else {
                    return Err(parser.error("expected a quoted import path"));
                };
                let path = path.clone();
                parser.advance()?;
                parser.optional(';')?;
                Declaration::Import(path)
            }
            "component" => {
                let name = parser.word()?;
                parser.symbol('{')?;
                let mut properties = Properties::new();
                while matches!(&parser.next, Token::Word(word) if word == "prop") {
                    parser.statement();
                    parser.advance()?;
                    let property = parser.word()?;
                    parser.property(&mut properties, property)?;
                }
                let (line, column) = parser.position();
                parser.statement();
                let kind = parser.word()?;
                let root = parser.element(kind, line, column, 0)?;
                parser.symbol('}')?;
                Declaration::Component(name, properties, root)
            }
            "style" | "theme" => {
                let name = parser.word()?;
                parser.symbol('{')?;
                let mut properties = Properties::new();
                while !parser.optional('}')? {
                    parser.statement();
                    let property = parser.word()?;
                    parser.property(&mut properties, property)?;
                }
                if word == "style" {
                    Declaration::Style(name, properties)
                } else {
                    Declaration::Theme(name, properties)
                }
            }
            _ => Declaration::Root(parser.element(word, line, column, 0)?),
        });
    }
    Ok(declarations)
}

pub(super) fn format(name: &str, source: &str) -> Result<String, Diagnostic> {
    let mut syntax = parser(name, source);
    syntax.statements = Some(Vec::new());
    declarations(&mut syntax)?;
    let mut starts = syntax
        .statements
        .expect("recording statements")
        .into_iter()
        .peekable();
    let mut lex = parser(name, source);
    let mut end = 0;
    let mut output = String::new();
    let mut depth = 0;
    let mut previous = "";
    loop {
        lex.advance()?;
        let mut comment = false;
        for (index, line) in source[end..lex.start].lines().map(str::trim).enumerate() {
            if !line.starts_with("//") {
                continue;
            }
            if index == 0 && !output.is_empty() {
                output.push(' ');
            } else {
                new_line(&mut output, depth);
            }
            output.push_str(line);
            comment = true;
        }
        if lex.next == Token::End {
            break;
        }
        let token = &source[lex.start..lex.offset];
        let statement = starts.next_if_eq(&lex.start).is_some();
        if token == "}" {
            depth -= 1;
        }
        if statement || comment || (token == "}" && previous != "{") {
            new_line(&mut output, depth);
        } else if !output.is_empty()
            && !matches!(token, ":" | ";" | "." | "}")
            && !matches!(previous, "$" | ".")
        {
            output.push(' ');
        }
        output.push_str(token);
        if token == "{" {
            depth += 1;
        }
        previous = token;
        end = lex.offset;
    }
    if !output.is_empty() {
        output.push('\n');
    }
    Ok(output)
}

fn new_line(output: &mut String, depth: usize) {
    if !output.is_empty() {
        output.push('\n');
    }
    for _ in 0..depth {
        output.push_str("    ");
    }
}

impl Parser<'_> {
    fn statement(&mut self) {
        if let Some(statements) = &mut self.statements {
            statements.push(self.start);
        }
    }

    fn position(&self) -> (usize, usize) {
        let line = self.lines.partition_point(|offset| *offset <= self.start);
        let column = self.source[self.lines[line - 1]..self.start]
            .chars()
            .count()
            + 1;
        (line, column)
    }

    fn error(&self, message: impl Into<String>) -> Diagnostic {
        let (line, column) = self.position();
        Diagnostic::new(self.name, line, column, message)
    }

    fn advance(&mut self) -> Result<(), Diagnostic> {
        loop {
            let remaining = &self.source[self.offset..];
            self.offset += remaining.len() - remaining.trim_start().len();
            let remaining = &self.source[self.offset..];
            if !remaining.starts_with("//") {
                break;
            }
            self.offset += remaining.find('\n').unwrap_or(remaining.len());
        }
        self.start = self.offset;
        let remaining = &self.source[self.start..];
        let Some(first) = remaining.chars().next() else {
            self.next = Token::End;
            return Ok(());
        };
        let (token, length) = match first {
            '"' => {
                let mut escaped = false;
                let end = remaining.char_indices().skip(1).find_map(|(index, ch)| {
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == '"' {
                        return Some(index + 1);
                    }
                    None
                });
                let length = end.ok_or_else(|| self.error("unterminated string"))?;
                let value = serde_json::from_str(&remaining[..length])
                    .map_err(|error| self.error(format!("invalid string: {error}")))?;
                (Token::String(value), length)
            }
            ch if ch.is_ascii_alphabetic() || ch == '_' => {
                let length = remaining
                    .bytes()
                    .take_while(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(byte))
                    .count();
                (Token::Word(remaining[..length].into()), length)
            }
            ch if ch.is_ascii_digit() || ch == '-' => {
                let length = remaining
                    .bytes()
                    .take_while(|byte| byte.is_ascii_digit() || b".-+eE".contains(byte))
                    .count();
                let value = remaining[..length]
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .ok_or_else(|| self.error("expected a finite number"))?;
                (Token::Number(value), length)
            }
            ch if "{}[]:;,$.<".contains(ch) => (Token::Symbol(ch), 1),
            ch => return Err(self.error(format!("unexpected character {ch:?}"))),
        };
        self.offset += length;
        self.next = token;
        Ok(())
    }

    fn optional(&mut self, symbol: char) -> Result<bool, Diagnostic> {
        if self.next != Token::Symbol(symbol) {
            return Ok(false);
        }
        self.advance()?;
        Ok(true)
    }

    fn symbol(&mut self, symbol: char) -> Result<(), Diagnostic> {
        if !self.optional(symbol)? {
            return Err(self.error(format!("expected '{symbol}'")));
        }
        Ok(())
    }

    fn word(&mut self) -> Result<String, Diagnostic> {
        let Token::Word(word) = &mut self.next else {
            return Err(self.error("expected a name"));
        };
        let word = std::mem::take(word);
        self.advance()?;
        Ok(word)
    }

    fn keyword(&mut self, keyword: &str) -> Result<bool, Diagnostic> {
        if !matches!(&self.next, Token::Word(word) if word == keyword) {
            return Ok(false);
        }
        self.advance()?;
        Ok(true)
    }

    fn expression(&mut self) -> Result<Expression, Diagnostic> {
        let left = self.atom()?;
        if self.optional('<')? {
            return Ok(Expression::Less(Box::new(left), Box::new(self.atom()?)));
        }
        Ok(left)
    }

    fn atom(&mut self) -> Result<Expression, Diagnostic> {
        if self.optional('$')? {
            let mut path = vec![self.word()?];
            while self.optional('.')? {
                path.push(self.word()?);
            }
            return Ok(Expression::Binding(path));
        }
        let value = match &mut self.next {
            Token::String(value) => Value::Text(std::mem::take(value)),
            Token::Number(value) => Value::Number(*value),
            Token::Word(word) if word == "true" || word == "false" => Value::Bool(word == "true"),
            _ => return Err(self.error("expected a string, number, boolean, or $binding")),
        };
        self.advance()?;
        Ok(Expression::Literal(value))
    }

    fn property(&mut self, properties: &mut Properties, name: String) -> Result<(), Diagnostic> {
        self.symbol(':')?;
        let value = self.expression()?;
        if properties.insert(name.clone(), value).is_some() {
            return Err(self.error(format!("duplicate property '{name}'")));
        }
        self.optional(';')?;
        Ok(())
    }

    fn block(
        &mut self,
        mut properties: Option<&mut Properties>,
        depth: usize,
    ) -> Result<Vec<Node>, Diagnostic> {
        if depth > 128 {
            return Err(self.error("UI nesting exceeds the parser stack limit (128)"));
        }
        self.symbol('{')?;
        let mut children = Vec::new();
        while !self.optional('}')? {
            self.statement();
            let (line, column) = self.position();
            let word = self.word()?;
            let node = match word.as_str() {
                "if" => {
                    let condition = self.expression()?;
                    let then = self.block(None, depth + 1)?;
                    let otherwise = if self.keyword("else")? {
                        self.block(None, depth + 1)?
                    } else {
                        Vec::new()
                    };
                    Node::If(condition, then, otherwise)
                }
                "for" => {
                    let name = self.word()?;
                    if !self.keyword("in")? {
                        return Err(self.error("expected 'in' after the list item name"));
                    }
                    let items = self.expression()?;
                    if !self.keyword("key")? {
                        return Err(self.error("expected 'key' and a stable list item key"));
                    }
                    let key = self.expression()?;
                    let children = self.block(None, depth + 1)?;
                    Node::For {
                        name,
                        items,
                        key,
                        children,
                    }
                }
                _ => {
                    if self.next == Token::Symbol(':') {
                        let properties = properties
                            .as_deref_mut()
                            .ok_or_else(|| self.error("properties belong inside elements"))?;
                        self.property(properties, word)?;
                        continue;
                    }
                    Node::Element(self.element(word, line, column, depth + 1)?)
                }
            };
            children.push(node);
        }
        Ok(children)
    }

    fn element(
        &mut self,
        kind: String,
        line: usize,
        column: usize,
        depth: usize,
    ) -> Result<Element, Diagnostic> {
        let mut properties = Properties::new();
        let children = self.block(Some(&mut properties), depth)?;
        Ok(Element {
            kind,
            source: self.name.into(),
            line,
            column,
            properties,
            children,
        })
    }
}
