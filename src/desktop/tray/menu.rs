use super::TrayError;
use ashpd::zbus::{
    Proxy,
    proxy::SignalStream,
    zvariant::{OwnedValue, Structure, Value},
};
use std::collections::HashMap;

type Properties = HashMap<String, OwnedValue>;
type WireItem = (i32, Properties, Vec<OwnedValue>);

/// A remote menu exported through the DBusMenu protocol.
#[derive(Debug)]
pub struct TrayMenu(Proxy<'static>);

impl TrayMenu {
    pub(super) fn new(proxy: Proxy<'static>) -> Self {
        Self(proxy)
    }

    /// Read the complete menu tree, starting at the standard root item.
    pub async fn layout(&self) -> Result<TrayMenuLayout, TrayError> {
        self.layout_at(0, -1, &[]).await
    }

    /// Read a subtree. A depth of `-1` retrieves all descendants, and an empty
    /// property list retrieves all properties.
    pub async fn layout_at(
        &self,
        parent: i32,
        depth: i32,
        properties: &[&str],
    ) -> Result<TrayMenuLayout, TrayError> {
        let (revision, root): (u32, WireItem) = self
            .0
            .call("GetLayout", &(parent, depth, properties))
            .await?;
        Ok(TrayMenuLayout {
            revision,
            root: TrayMenuItem::decode(root)?,
        })
    }

    /// Tell the item that a menu is about to open.
    ///
    /// When the service returns `true`, fetch the affected layout again
    /// before displaying it.
    pub async fn about_to_show(&self, id: i32) -> Result<bool, TrayError> {
        self.0.call("AboutToShow", &(id,)).await
    }

    /// Forward a click using the event's timestamp in milliseconds.
    pub async fn click(&self, id: i32, timestamp: u32) -> Result<(), TrayError> {
        self.event(id, "clicked", &Value::I32(0), timestamp).await
    }

    /// Forward a DBusMenu event with its variant-specific payload.
    pub async fn event(
        &self,
        id: i32,
        name: &str,
        payload: &Value<'_>,
        timestamp: u32,
    ) -> Result<(), TrayError> {
        self.0.call("Event", &(id, name, payload, timestamp)).await
    }

    /// Subscribe to menu updates such as `LayoutUpdated`, `ItemsPropertiesUpdated`
    /// and `ItemActivationRequested`. Subscribe before the initial layout read
    /// if updates between setup and that read would matter.
    pub async fn changes(&self) -> Result<SignalStream<'static>, TrayError> {
        self.0.receive_all_signals().await
    }
}

/// The reported layout revision and its menu subtree.
#[derive(Debug)]
pub struct TrayMenuLayout {
    /// The revision returned by the menu service.
    pub revision: u32,
    /// The requested root item.
    pub root: TrayMenuItem,
}

/// One menu item, its protocol properties and its ordered children.
#[derive(Debug)]
pub struct TrayMenuItem {
    /// Identifier to pass back to the menu service.
    pub id: i32,
    /// Properties such as `label`, `type`, `toggle-state`, and `icon-name`.
    pub properties: HashMap<String, OwnedValue>,
    /// Child items in display order.
    pub children: Vec<Self>,
}

impl TrayMenuItem {
    fn decode((id, properties, children): WireItem) -> Result<Self, TrayError> {
        let children = children
            .into_iter()
            .map(|child| {
                let structure = Structure::try_from(child)?;
                Self::decode(structure.try_into()?)
            })
            .collect::<Result<_, TrayError>>()?;
        Ok(Self {
            id,
            properties,
            children,
        })
    }

    /// The display label as sent by the application, including mnemonic markup.
    pub fn label(&self) -> Option<&str> {
        self.properties
            .get("label")
            .and_then(|value| value.try_into().ok())
    }

    /// Whether the item is enabled (enabled by default).
    pub fn is_enabled(&self) -> bool {
        self.properties
            .get("enabled")
            .and_then(|value| value.try_into().ok())
            .unwrap_or(true)
    }

    /// Whether the item is visible (visible by default).
    pub fn is_visible(&self) -> bool {
        self.properties
            .get("visible")
            .and_then(|value| value.try_into().ok())
            .unwrap_or(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_variant_children_in_service_order() {
        let child = |id| {
            let data: WireItem = (id, Properties::new(), Vec::new());
            OwnedValue::try_from(Value::new(data)).unwrap()
        };
        let node = TrayMenuItem::decode((0, Properties::new(), vec![child(9), child(2)])).unwrap();
        assert_eq!(
            node.children
                .iter()
                .map(|child| child.id)
                .collect::<Vec<_>>(),
            [9, 2]
        );
        assert!(node.children[0].is_visible());
        assert!(node.children[0].is_enabled());
    }
}
