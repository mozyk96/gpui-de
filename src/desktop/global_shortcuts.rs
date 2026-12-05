//! User-configurable global shortcuts through XDG Desktop Portal.
//!
//! This is a D-Bus desktop service independent of the Wayland compositor
//! integration. It requires a running portal that supports Global Shortcuts.
//! Open a session only when the application needs shortcuts.
//!
//! ```no_run
//! use glide_ui::desktop::global_shortcuts::{GlobalShortcutSession, NewShortcut, PortalError};
//!
//! async fn install_shortcuts() -> Result<(), PortalError> {
//!     let session = GlobalShortcutSession::connect().await?;
//!     let activations = session.activated().await?;
//!     let bound = session.bind(&[
//!         NewShortcut::new("open-launcher", "Open launcher"),
//!     ], None).await?;
//!     // Consume `activations` while the application is listening.
//!     // Use the returned shortcuts to show what the user chose to bind.
//!     println!("{} shortcuts bound", bound.len());
//!     drop(activations);
//!     session.close().await
//! }
//! ```

use ashpd::{
    desktop::{
        Session,
        global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, ListShortcutsOptions},
    },
    zbus::Connection,
};
use futures_core::Stream;

pub use ashpd::desktop::global_shortcuts::{
    Activated, Deactivated, NewShortcut, Shortcut, ShortcutsChanged,
};
pub use ashpd::{Error as PortalError, WindowIdentifier};

/// A single Global Shortcuts session.
///
/// Each session uses its own bus connection, created by
/// [`Connection::session`], which opens a fresh D-Bus connection instead of
/// sharing a process-wide one. The desktop
/// portal delivers shortcut notifications to the connection that created the
/// session, so concurrent sessions subscribe independently. Call
/// [`Self::close`] when finished to close the portal session explicitly.
#[derive(Debug)]
pub struct GlobalShortcutSession {
    portal: GlobalShortcuts,
    session: Session<GlobalShortcuts>,
}

impl GlobalShortcutSession {
    /// Open an unbound shortcuts session on the user's session bus.
    pub async fn connect() -> Result<Self, PortalError> {
        let connection = Connection::session().await?;
        let portal = GlobalShortcuts::with_connection(connection).await?;
        let session = portal.create_session(Default::default()).await?;
        Ok(Self { portal, session })
    }

    /// Request bindings for this session. The portal may show a consent dialog.
    ///
    /// A session can attempt to bind shortcuts only once. Subscribe to events
    /// before binding if early activations matter. The result contains the
    /// subset of shortcuts the portal bound; a preferred trigger is a hint
    /// and may differ from the user's actual configuration.
    pub async fn bind(
        &self,
        shortcuts: &[NewShortcut],
        parent: Option<&WindowIdentifier>,
    ) -> Result<Vec<Shortcut>, PortalError> {
        let request = self
            .portal
            .bind_shortcuts(
                &self.session,
                shortcuts,
                parent,
                BindShortcutsOptions::default(),
            )
            .await?;
        Ok(request.response()?.shortcuts().to_owned())
    }

    /// Read the shortcuts associated with this application or active session.
    pub async fn list(&self) -> Result<Vec<Shortcut>, PortalError> {
        let request = self
            .portal
            .list_shortcuts(&self.session, ListShortcutsOptions::default())
            .await?;
        Ok(request.response()?.shortcuts().to_owned())
    }

    /// Subscribe to activations, using the IDs originally supplied to [`Self::bind`].
    pub async fn activated(&self) -> Result<impl Stream<Item = Activated> + '_, PortalError> {
        self.portal.receive_activated().await
    }

    /// Subscribe to deactivations, such as release of a held shortcut.
    pub async fn deactivated(&self) -> Result<impl Stream<Item = Deactivated> + '_, PortalError> {
        self.portal.receive_deactivated().await
    }

    /// Subscribe to changes made to the session's shortcuts.
    pub async fn shortcuts_changed(
        &self,
    ) -> Result<impl Stream<Item = ShortcutsChanged> + '_, PortalError> {
        self.portal.receive_shortcuts_changed().await
    }

    /// Unbind the session's shortcuts and close the portal session.
    pub async fn close(self) -> Result<(), PortalError> {
        self.session.close().await
    }
}
