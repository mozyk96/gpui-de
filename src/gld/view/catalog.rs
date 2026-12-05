use super::{Action, Diagnostic, Resolved, State, Value, View, flag, label, text};
use crate::{
    gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled},
    widgets::{
        Disableable,
        button::Button,
        menu::{DropdownMenu, PopupMenuItem},
        separator::Separator,
        tab::{Tab, TabBar},
        table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow},
    },
};
use std::rc::Rc;

impl View {
    pub(super) fn render_catalog(
        &self,
        node: &Resolved,
        id: SharedString,
        cx: &Context<Self>,
    ) -> AnyElement {
        let properties = node.properties();
        let on_change = text(properties, "on-change").map(|name| {
            let name = name.to_owned();
            let handler = self.actions[&name].clone();
            cx.listener(move |view, index: &usize, window, cx| {
                handler(
                    Action {
                        name: name.clone(),
                        value: Some(Value::Number(*index as f64)),
                    },
                    &mut view.state,
                    window,
                    cx,
                );
                cx.notify();
            })
        });
        match node.kind() {
            "Tabs" => {
                let items = sequence(properties, "items").expect("validated tab items");
                let mut tabs = TabBar::new(id).underline().children(
                    items
                        .iter()
                        .map(|item| Tab::new().label(display(item).expect("validated tab label"))),
                );
                if let Some(Value::Number(index)) = properties.get("selected") {
                    tabs = tabs.selected_index(*index as usize);
                }
                if let Some(handler) = on_change {
                    tabs = tabs.on_click(handler);
                }
                tabs.into_any_element()
            }
            "Menu" => {
                let items: Vec<_> = sequence(properties, "items")
                    .expect("validated menu items")
                    .iter()
                    .map(|item| display(item).expect("validated menu label"))
                    .collect();
                let on_change = on_change.map(Rc::new);
                Button::new(id)
                    .label(label(properties))
                    .dropdown_caret(true)
                    .disabled(flag(properties, "disabled"))
                    .dropdown_menu(move |menu, _, _| {
                        items.iter().enumerate().fold(menu, |menu, (index, text)| {
                            let mut item = PopupMenuItem::new(text.clone());
                            if let Some(handler) = on_change.clone() {
                                item =
                                    item.on_click(move |_, window, cx| handler(&index, window, cx));
                            }
                            menu.item(item)
                        })
                    })
                    .into_any_element()
            }
            "Table" => {
                let headings = sequence(properties, "columns").expect("validated table columns");
                let columns = headings.iter().map(|value| {
                    TableHead::new()
                        .flex_1()
                        .min_w_0()
                        .child(display(value).expect("validated table heading"))
                });
                let header = TableHeader::new().child(TableRow::new().children(columns));
                let rows = sequence(properties, "rows").expect("validated table rows");
                let body = TableBody::new().children(rows.iter().map(|row| {
                    let Value::List(cells) = row else {
                        unreachable!("validated table row")
                    };
                    TableRow::new().children(cells.iter().map(|value| {
                        TableCell::new()
                            .flex_1()
                            .min_w_0()
                            .child(display(value).expect("validated table cell"))
                    }))
                }));
                Table::new()
                    .accessibility_label(label(properties))
                    .child(header)
                    .child(body)
                    .into_any_element()
            }
            "Separator" => Separator::horizontal().into_any_element(),
            _ => unreachable!("only catalog controls use this renderer"),
        }
    }
}

pub(super) fn validate(node: &Resolved) -> Result<(), Diagnostic> {
    let properties = node.properties();
    match node.kind() {
        "Tabs" | "Menu" => {
            let Some(items) = sequence(properties, "items") else {
                return Err(node.error("'items' requires a list of text labels"));
            };
            if !items.iter().all(|item| matches!(item, Value::Text(_))) {
                return Err(node.error("'items' requires a list of text labels"));
            }
            if let Some(value) = properties.get("selected")
                && !matches!(value, Value::Number(index) if index.fract() == 0. && (0. ..items.len() as f64).contains(index))
            {
                return Err(
                    node.error("'selected' requires an index into 'items' starting at zero")
                );
            }
        }
        "Table" => {
            let Some(columns) = sequence(properties, "columns") else {
                return Err(node.error("'columns' requires a nonempty list of text labels"));
            };
            if columns.is_empty()
                || !columns
                    .iter()
                    .all(|column| matches!(column, Value::Text(_)))
            {
                return Err(node.error("'columns' requires a nonempty list of text labels"));
            }
            let Some(rows) = sequence(properties, "rows") else {
                return Err(node.error("'rows' requires a list of row lists"));
            };
            for row in rows {
                let Value::List(cells) = row else {
                    return Err(node.error("each row must be a list of cells"));
                };
                if cells.len() != columns.len()
                    || cells
                        .iter()
                        .any(|cell| matches!(cell, Value::List(_) | Value::Record(_)))
                {
                    return Err(
                        node.error("each row needs one text, number, or boolean cell per column")
                    );
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn sequence<'a>(properties: &'a State, name: &str) -> Option<&'a [Value]> {
    match properties.get(name)? {
        Value::List(items) => Some(items),
        _ => None,
    }
}

fn display(value: &Value) -> Option<SharedString> {
    match value {
        Value::Text(text) => Some(text.clone().into()),
        Value::Number(number) => Some(number.to_string().into()),
        Value::Bool(flag) => Some(flag.to_string().into()),
        _ => None,
    }
}
