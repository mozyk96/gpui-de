//! Linux tray hosting through the StatusNotifierWatcher D-Bus service.
//!
//! For a panel, register a [`TrayHost`], subscribe to item changes, then read
//! the initial item list. Use each item's icon and metadata to build your
//! own UI. This module uses the `org.kde.StatusNotifier*` interfaces used by
//! Linux desktop watchers; it does not depend on any Wayland protocol.
//!
//! ```no_run
//! use glide_ui::desktop::tray::{TrayError, TrayHost};
//!
//! async fn connect_panel() -> Result<(), TrayError> {
//!     let tray = TrayHost::register().await?;
//!     let _changes = tray.changes().await?;
//!     for id in tray.items().await? {
//!         if let Ok(item) = tray.item(&id).await {
//!             println!("{:?}", item.title().await);
//!         }
//!     }
//!     Ok(())
//! }
//! ```

use ashpd::zbus::{Connection, Proxy, proxy, zvariant::OwnedObjectPath};
use futures_core::Stream;
use futures_util::StreamExt;
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use std::{
    future::ready,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// An error communicating with the watcher or a tray item.
pub use ashpd::zbus::Error as TrayError;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
static NEXT_HOST: AtomicU64 = AtomicU64::new(1);

mod menu;
pub use menu::{TrayMenu, TrayMenuItem, TrayMenuLayout};

/// A StatusNotifier item address reported by the watcher.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TrayItemId {
    service: String,
    path: String,
}

impl TrayItemId {
    fn from_address(address: String) -> Self {
        if let Some((service, path)) = address.split_once('/') {
            Self {
                service: service.to_owned(),
                path: format!("/{path}"),
            }
        } else {
            Self {
                service: address,
                path: "/StatusNotifierItem".into(),
            }
        }
    }

    /// The item's session-bus name.
    pub fn service(&self) -> &str {
        &self.service
    }

    /// The item's D-Bus object path.
    pub fn path(&self) -> &str {
        &self.path
    }
}

/// An item joined or left the watcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayChange {
    /// A new item can be displayed.
    Added(TrayItemId),
    /// Remove the item from the UI and release its proxy.
    Removed(TrayItemId),
}

/// A connection to a session-bus tray watcher.
///
/// A registered host owns a unique session-bus name. Call [`Self::close`]
/// when the tray is no longer needed so the name is released explicitly.
#[derive(Debug)]
pub struct TrayHost {
    proxy: Proxy<'static>,
    name: Option<String>,
}

impl TrayHost {
    /// Connect to the watcher without registering a host.
    ///
    /// A watcher must already be available to read or observe items.
    pub async fn observe() -> Result<Self, TrayError> {
        let connection = Connection::session().await?;
        let proxy = new_proxy(
            &connection,
            WATCHER.into(),
            "/StatusNotifierWatcher".into(),
            WATCHER,
        )
        .await?;
        Ok(Self { proxy, name: None })
    }

    /// Connect and register a host with the running watcher.
    ///
    /// Keep this handle, its item proxies and its change stream only as long
    /// as the tray is needed. If the watcher restarts, register again. Call
    /// [`Self::close`] to release the host's D-Bus name before the connection
    /// is dropped, especially when item proxies outlive the host.
    pub async fn register() -> Result<Self, TrayError> {
        let mut host = Self::observe().await?;
        let id = NEXT_HOST.fetch_add(1, Ordering::Relaxed);
        let name = format!("org.kde.StatusNotifierHost-{}-{id}", std::process::id());
        host.proxy.connection().request_name(name.as_str()).await?;
        host.proxy
            .call::<_, _, ()>("RegisterStatusNotifierHost", &name)
            .await?;
        host.name = Some(name);
        Ok(host)
    }

    /// Release the host's session-bus name.
    ///
    /// Does nothing for a host created by [`Self::observe`]. Dropping a
    /// `TrayHost` also closes its private D-Bus connection, but item proxies
    /// created from it can keep that connection alive, so explicit closure is
    /// preferable once the tray is gone.
    pub async fn close(mut self) -> Result<(), TrayError> {
        if let Some(name) = self.name.take() {
            self.proxy.connection().release_name(name.as_str()).await?;
        }
        Ok(())
    }

    /// Read the currently registered items.
    pub async fn items(&self) -> Result<Vec<TrayItemId>, TrayError> {
        let items: Vec<String> = self
            .proxy
            .get_property("RegisteredStatusNotifierItems")
            .await?;
        Ok(items.into_iter().map(TrayItemId::from_address).collect())
    }

    /// Listen for item registrations and removals in watcher-signal order.
    pub async fn changes(
        &self,
    ) -> Result<impl Stream<Item = Result<TrayChange, TrayError>> + '_, TrayError> {
        Ok(self
            .proxy
            .receive_all_signals()
            .await?
            .filter_map(|message| {
                let header = message.header();
                let change: Option<fn(TrayItemId) -> TrayChange> =
                    match header.member().map(|name| name.as_str()) {
                        Some("StatusNotifierItemRegistered") => Some(TrayChange::Added),
                        Some("StatusNotifierItemUnregistered") => Some(TrayChange::Removed),
                        _ => None,
                    };
                ready(change.map(|change| {
                    message
                        .body()
                        .deserialize::<String>()
                        .map(|address| change(TrayItemId::from_address(address)))
                }))
            }))
    }

    /// Open the D-Bus proxy for one reported item.
    pub async fn item(&self, id: &TrayItemId) -> Result<TrayItem, TrayError> {
        let proxy = new_proxy(
            self.proxy.connection(),
            id.service.clone(),
            id.path.clone(),
            ITEM,
        )
        .await?;
        Ok(TrayItem { proxy })
    }
}

async fn new_proxy(
    connection: &Connection,
    service: String,
    path: String,
    interface: &'static str,
) -> Result<Proxy<'static>, TrayError> {
    proxy::Builder::new(connection)
        .destination(service)?
        .path(path)?
        .interface(interface)?
        .cache_properties(proxy::CacheProperties::No)
        .build()
        .await
}

/// A remote StatusNotifier item.
#[derive(Debug)]
pub struct TrayItem {
    proxy: Proxy<'static>,
}

impl TrayItem {
    /// Read the item's display title.
    pub async fn title(&self) -> Result<String, TrayError> {
        self.proxy.get_property("Title").await
    }

    /// Read the status (`Passive`, `Active`, or `NeedsAttention`).
    pub async fn status(&self) -> Result<String, TrayError> {
        self.proxy.get_property("Status").await
    }

    /// Read the themed icon name. An empty name indicates a pixmap fallback.
    pub async fn icon_name(&self) -> Result<String, TrayError> {
        self.proxy.get_property("IconName").await
    }

    /// Read the item's icon candidates as GPUI images.
    ///
    /// Invalid pixmaps are ignored so one malformed candidate does not
    /// discard the remaining sizes.
    pub async fn icon_images(&self) -> Result<Vec<Arc<RenderImage>>, TrayError> {
        let icons: Vec<(i32, i32, Vec<u8>)> = self.proxy.get_property("IconPixmap").await?;
        Ok(icons
            .into_iter()
            .filter_map(|(w, h, bytes)| pixmap_image(w, h, bytes))
            .collect())
    }

    /// Read the optional D-Bus menu object path.
    pub async fn menu_path(&self) -> Result<Option<String>, TrayError> {
        let menu: OwnedObjectPath = self.proxy.get_property("Menu").await?;
        Ok((menu.as_str() != "/").then(|| menu.as_str().to_owned()))
    }

    /// Connect to the item's exported DBusMenu for rendering it in your own panel.
    ///
    /// Returns `None` if the item advertises no menu. Such items may still
    /// implement [`Self::context_menu`].
    pub async fn menu(&self) -> Result<Option<TrayMenu>, TrayError> {
        let Some(path) = self.menu_path().await? else {
            return Ok(None);
        };
        let proxy = new_proxy(
            self.proxy.connection(),
            self.proxy.destination().as_str().to_owned(),
            path,
            "com.canonical.dbusmenu",
        )
        .await?;
        Ok(Some(TrayMenu::new(proxy)))
    }

    /// Whether the primary action should show a menu instead of activating.
    pub async fn is_menu(&self) -> Result<bool, TrayError> {
        self.proxy.get_property("ItemIsMenu").await
    }

    /// Notify the item of a primary click at the provided screen position.
    pub async fn activate(&self, x: i32, y: i32) -> Result<(), TrayError> {
        self.proxy.call("Activate", &(x, y)).await
    }

    /// Notify the item of a secondary click at the provided screen position.
    pub async fn secondary_activate(&self, x: i32, y: i32) -> Result<(), TrayError> {
        self.proxy.call("SecondaryActivate", &(x, y)).await
    }

    /// Request the item's context menu at the provided screen position.
    pub async fn context_menu(&self, x: i32, y: i32) -> Result<(), TrayError> {
        self.proxy.call("ContextMenu", &(x, y)).await
    }

    /// Forward a scroll delta in the requested orientation.
    pub async fn scroll(&self, delta: i32, horizontal: bool) -> Result<(), TrayError> {
        let orientation = if horizontal { "horizontal" } else { "vertical" };
        self.proxy.call("Scroll", &(delta, orientation)).await
    }

    /// Subscribe to item updates such as `NewIcon` and `NewStatus`.
    ///
    /// This returns the raw item signals, including any extension signals.
    /// Re-read the corresponding properties when the UI needs fresh data.
    pub async fn changes(&self) -> Result<proxy::SignalStream<'static>, TrayError> {
        self.proxy.receive_all_signals().await
    }
}

fn pixmap_image(width: i32, height: i32, mut argb: Vec<u8>) -> Option<Arc<RenderImage>> {
    let width = u32::try_from(width).ok()?;
    let height = u32::try_from(height).ok()?;
    let expected = u64::from(width)
        .checked_mul(u64::from(height))?
        .checked_mul(4)?;
    if width == 0 || height == 0 || usize::try_from(expected).ok()? != argb.len() {
        return None;
    }
    // SNI uses network-order ARGB; GPUI expects BGRA bytes.
    for pixel in argb.as_chunks_mut::<4>().0 {
        let [alpha, red, green, blue] = *pixel;
        *pixel = [blue, green, red, alpha];
    }
    let frame = Frame::new(RgbaImage::from_raw(width, height, argb)?);
    Some(Arc::new(RenderImage::new(vec![frame])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_watcher_addresses_and_converts_icon_bytes() {
        let id = TrayItemId::from_address(":1.30/tray/custom".into());
        assert_eq!(id.service(), ":1.30");
        assert_eq!(id.path(), "/tray/custom");
        let id = TrayItemId::from_address("org.example.Tray".into());
        assert_eq!(id.path(), "/StatusNotifierItem");

        let image = pixmap_image(1, 1, vec![0x80, 0x50, 0x30, 0x10]).unwrap();
        assert_eq!(image.as_bytes(0), Some([0x10, 0x30, 0x50, 0x80].as_slice()));
        assert!(pixmap_image(2, 2, vec![0; 4]).is_none());
    }

    #[test]
    #[ignore = "requires a running tray watcher; does not register a host"]
    fn can_observe_items_without_changing_the_desktop() {
        pollster::block_on(async {
            let tray = TrayHost::observe().await.unwrap();
            let _changes = tray.changes().await.unwrap();
            let _items = tray.items().await.unwrap();
        });
    }
}
