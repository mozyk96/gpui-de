//! Standard `ext-workspace-v1` discovery and control.
//!
//! The compositor must advertise the protocol. The monitor uses a separate
//! Wayland connection, so it can run on a worker without borrowing the GPUI
//! window. No workspace support is inferred from a compositor's name.
//!
//! ```no_run
//! use glide_ui::desktop::wayland::workspaces::WorkspaceMonitor;
//!
//! fn read_workspaces() -> glide_ui::gpui::Result<()> {
//!     let Some(mut monitor) = WorkspaceMonitor::connect()? else {
//!         return Ok(());
//!     };
//!     println!("{} workspaces", monitor.snapshot().workspaces.len());
//!     if monitor.dispatch()? {
//!         println!("Workspace configuration changed");
//!     }
//!     Ok(())
//! }
//! ```

use anyhow::{Context, Result, ensure};
use std::{
    collections::{HashMap, HashSet},
    os::fd::{AsFd, BorrowedFd},
    sync::atomic::{AtomicU64, Ordering},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    backend::ObjectId,
    event_created_child,
    globals::{BindError, GlobalListContents, registry_queue_init},
    protocol::{wl_output, wl_registry},
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1 as group, ext_workspace_handle_v1 as workspace,
    ext_workspace_manager_v1 as manager,
};

static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);

/// An opaque handle valid until this workspace is removed or the monitor closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkspaceId(u64);

/// An opaque handle valid until this workspace group is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkspaceGroupId(u64);

/// A workspace reported by the compositor.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Workspace {
    /// Handle for actions on this workspace.
    pub id: WorkspaceId,
    /// Optional compositor-provided key that may survive reconnects.
    pub persistent_id: Option<String>,
    /// Display name, which may change and need not be unique.
    pub name: String,
    /// Compositor-defined grid coordinates; empty if no layout was supplied.
    pub coordinates: Vec<u32>,
    /// Whether the workspace is active.
    pub active: bool,
    /// Whether the workspace requests attention.
    pub urgent: bool,
    /// Whether the compositor marks the workspace hidden.
    pub hidden: bool,
    /// Whether activation is allowed.
    pub can_activate: bool,
    /// Whether deactivation is allowed.
    pub can_deactivate: bool,
    /// Whether removal is allowed.
    pub can_remove: bool,
    /// Whether moving the workspace to another group is allowed.
    pub can_assign: bool,
}

/// A group of workspaces and its associated outputs.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct WorkspaceGroup {
    /// Handle for creating or assigning workspaces.
    pub id: WorkspaceGroupId,
    /// Names advertised by `wl_output` version 4; older outputs may lack names.
    pub outputs: Vec<String>,
    /// Workspace handles in the group.
    pub workspaces: Vec<WorkspaceId>,
    /// Whether new workspaces can be created in this group.
    pub can_create: bool,
}

/// A complete workspace update as of the last protocol `done` event.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct WorkspaceSnapshot {
    /// Reported workspaces, including those without a group yet.
    pub workspaces: Vec<Workspace>,
    /// Reported groups and their output associations.
    pub groups: Vec<WorkspaceGroup>,
}

/// A connection to the Wayland workspace manager.
pub struct WorkspaceMonitor {
    manager: manager::ExtWorkspaceManagerV1,
    queue: EventQueue<State>,
    state: State,
}

impl WorkspaceMonitor {
    /// Discover the protocol and get an initial snapshot.
    ///
    /// Returns `Ok(None)` if the compositor does not advertise the protocol.
    /// This performs Wayland round trips; call on a worker if necessary.
    pub fn connect() -> Result<Option<Self>> {
        let connection = Connection::connect_to_env().context("connect to Wayland")?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
        let handle = queue.handle();
        let mut state = State::default();
        // Bind outputs before the manager so group notifications can reference them.
        globals.contents().with_list(|list| {
            for global in list.iter().filter(|global| global.interface == "wl_output") {
                state.bind_output(globals.registry(), &handle, global.name, global.version);
            }
        });
        let manager = match globals.bind(&handle, 1..=1, ()) {
            Ok(manager) => manager,
            Err(BindError::NotPresent) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        queue.roundtrip(&mut state)?;
        Ok(Some(Self {
            manager,
            queue,
            state,
        }))
    }

    /// Return the last complete snapshot.
    pub fn snapshot(&self) -> &WorkspaceSnapshot {
        &self.state.snapshot
    }

    /// Whether the compositor is still publishing workspace events.
    pub fn is_active(&self) -> bool {
        !self.state.finished
    }

    /// Dispatch a batch of events, returning whether the snapshot changed.
    ///
    /// This may block until there are events. On a readiness-driven loop call
    /// after the monitor's file descriptor becomes readable. After the
    /// compositor finishes the protocol it returns without blocking.
    pub fn dispatch(&mut self) -> Result<bool> {
        if self.state.finished {
            return Ok(false);
        }
        let before = self.state.revision;
        self.queue.blocking_dispatch(&mut self.state)?;
        self.queue.flush()?;
        Ok(before != self.state.revision)
    }

    /// Request that a workspace become active and synchronize with the compositor.
    pub fn activate(&mut self, id: WorkspaceId) -> Result<()> {
        let workspace = self.tracked_workspace(id)?;
        ensure!(workspace.info.can_activate, "workspace cannot be activated");
        workspace.handle.activate();
        self.commit()
    }

    /// Request that a workspace become inactive.
    pub fn deactivate(&mut self, id: WorkspaceId) -> Result<()> {
        let workspace = self.tracked_workspace(id)?;
        ensure!(
            workspace.info.can_deactivate,
            "workspace cannot be deactivated"
        );
        workspace.handle.deactivate();
        self.commit()
    }

    /// Request creation of a workspace in the given group.
    pub fn create(&mut self, id: WorkspaceGroupId, name: impl Into<String>) -> Result<()> {
        let group = self.tracked_group(id)?;
        ensure!(group.can_create, "group does not allow workspace creation");
        let name = name.into();
        ensure!(!name.contains('\0'), "workspace name contains a null byte");
        group.handle.create_workspace(name);
        self.commit()
    }

    /// Request that a workspace be reassigned to the given group.
    pub fn assign(&mut self, id: WorkspaceId, group: WorkspaceGroupId) -> Result<()> {
        let workspace = self.tracked_workspace(id)?;
        ensure!(workspace.info.can_assign, "workspace cannot be reassigned");
        workspace.handle.assign(&self.tracked_group(group)?.handle);
        self.commit()
    }

    /// Request removal of a workspace.
    pub fn remove(&mut self, id: WorkspaceId) -> Result<()> {
        let workspace = self.tracked_workspace(id)?;
        ensure!(workspace.info.can_remove, "workspace cannot be removed");
        workspace.handle.remove();
        self.commit()
    }

    fn tracked_workspace(&self, id: WorkspaceId) -> Result<&TrackedWorkspace> {
        ensure!(self.is_active(), "workspace manager is no longer active");
        self.state
            .workspaces
            .values()
            .find(|workspace| workspace.info.id == id)
            .context("workspace is no longer managed")
    }

    fn tracked_group(&self, id: WorkspaceGroupId) -> Result<&TrackedGroup> {
        ensure!(self.is_active(), "workspace manager is no longer active");
        self.state
            .groups
            .values()
            .find(|group| group.id == id)
            .context("workspace group is no longer managed")
    }

    // A protocol round trip confirms the request was delivered. Individual
    // actions have no acknowledgement; state is read from later events.
    fn commit(&mut self) -> Result<()> {
        self.manager.commit();
        self.queue.roundtrip(&mut self.state)?;
        Ok(())
    }
}

impl AsFd for WorkspaceMonitor {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.queue.as_fd()
    }
}

struct TrackedWorkspace {
    handle: workspace::ExtWorkspaceHandleV1,
    info: Workspace,
}

struct TrackedGroup {
    id: WorkspaceGroupId,
    handle: group::ExtWorkspaceGroupHandleV1,
    outputs: HashSet<ObjectId>,
    workspaces: HashSet<ObjectId>,
    can_create: bool,
}

#[derive(Default)]
struct State {
    outputs: HashMap<u32, wl_output::WlOutput>,
    output_names: HashMap<ObjectId, String>,
    workspaces: HashMap<ObjectId, TrackedWorkspace>,
    groups: HashMap<ObjectId, TrackedGroup>,
    snapshot: WorkspaceSnapshot,
    revision: u64,
    finished: bool,
}

impl State {
    fn bind_output(
        &mut self,
        registry: &wl_registry::WlRegistry,
        queue: &QueueHandle<Self>,
        name: u32,
        version: u32,
    ) {
        self.outputs.entry(name).or_insert_with(|| {
            registry.bind::<wl_output::WlOutput, _, _>(name, version.min(4), queue, ())
        });
    }

    fn publish(&mut self) {
        let mut workspaces: Vec<_> = self.workspaces.values().map(|ws| ws.info.clone()).collect();
        workspaces.sort_unstable_by_key(|workspace| workspace.id);
        let mut groups: Vec<_> = self
            .groups
            .values()
            .map(|group| {
                let mut outputs: Vec<_> = group
                    .outputs
                    .iter()
                    .filter_map(|id| self.output_names.get(id).cloned())
                    .collect();
                outputs.sort_unstable();
                let mut workspaces: Vec<_> = group
                    .workspaces
                    .iter()
                    .filter_map(|id| self.workspaces.get(id).map(|ws| ws.info.id))
                    .collect();
                workspaces.sort_unstable();
                WorkspaceGroup {
                    id: group.id,
                    outputs,
                    workspaces,
                    can_create: group.can_create,
                }
            })
            .collect();
        groups.sort_unstable_by_key(|group| group.id);
        let snapshot = WorkspaceSnapshot { workspaces, groups };
        if self.snapshot != snapshot {
            self.snapshot = snapshot;
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "wl_output" => {
                state.bind_output(registry, queue, name, version);
            }
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(output) = state.outputs.remove(&name) {
                    state.output_names.remove(&output.id());
                    if output.version() >= 3 {
                        output.release();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            state.output_names.insert(output.id(), name);
        }
    }
}

impl Dispatch<manager::ExtWorkspaceManagerV1, ()> for State {
    event_created_child!(Self, manager::ExtWorkspaceManagerV1, [
        manager::EVT_WORKSPACE_GROUP_OPCODE => (group::ExtWorkspaceGroupHandleV1, ()),
        manager::EVT_WORKSPACE_OPCODE => (workspace::ExtWorkspaceHandleV1, ()),
    ]);

    fn event(
        state: &mut Self,
        _: &manager::ExtWorkspaceManagerV1,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            manager::Event::WorkspaceGroup { workspace_group } => {
                state.groups.insert(
                    workspace_group.id(),
                    TrackedGroup {
                        id: WorkspaceGroupId(NEXT_HANDLE.fetch_add(1, Ordering::Relaxed)),
                        handle: workspace_group,
                        outputs: HashSet::new(),
                        workspaces: HashSet::new(),
                        can_create: false,
                    },
                );
            }
            manager::Event::Workspace { workspace } => {
                state.workspaces.insert(
                    workspace.id(),
                    TrackedWorkspace {
                        handle: workspace,
                        info: Workspace {
                            id: WorkspaceId(NEXT_HANDLE.fetch_add(1, Ordering::Relaxed)),
                            persistent_id: None,
                            name: String::new(),
                            coordinates: Vec::new(),
                            active: false,
                            urgent: false,
                            hidden: false,
                            can_activate: false,
                            can_deactivate: false,
                            can_remove: false,
                            can_assign: false,
                        },
                    },
                );
            }
            manager::Event::Done => state.publish(),
            manager::Event::Finished => {
                state.finished = true;
                state.groups.clear();
                state.workspaces.clear();
                state.publish();
            }
            _ => {}
        }
    }
}

impl Dispatch<group::ExtWorkspaceGroupHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        group: &group::ExtWorkspaceGroupHandleV1,
        event: group::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(tracked) = state.groups.get_mut(&group.id()) else {
            return;
        };
        match event {
            group::Event::Capabilities { capabilities } => {
                let capabilities =
                    group::GroupCapabilities::from_bits_truncate(capabilities.into());
                tracked.can_create =
                    capabilities.contains(group::GroupCapabilities::CreateWorkspace);
            }
            group::Event::OutputEnter { output } => {
                tracked.outputs.insert(output.id());
            }
            group::Event::OutputLeave { output } => {
                tracked.outputs.remove(&output.id());
            }
            group::Event::WorkspaceEnter { workspace } => {
                tracked.workspaces.insert(workspace.id());
            }
            group::Event::WorkspaceLeave { workspace } => {
                tracked.workspaces.remove(&workspace.id());
            }
            group::Event::Removed => {
                group.destroy();
                state.groups.remove(&group.id());
            }
            _ => {}
        }
    }
}

impl Dispatch<workspace::ExtWorkspaceHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        workspace: &workspace::ExtWorkspaceHandleV1,
        event: workspace::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(tracked) = state.workspaces.get_mut(&workspace.id()) else {
            return;
        };
        match event {
            workspace::Event::Id { id } => tracked.info.persistent_id = Some(id),
            workspace::Event::Name { name } => tracked.info.name = name,
            workspace::Event::Coordinates { coordinates } => {
                tracked.info.coordinates = coordinates
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .copied()
                    .map(u32::from_ne_bytes)
                    .collect();
            }
            workspace::Event::State { state: flags } => {
                let flags = workspace::State::from_bits_truncate(flags.into());
                tracked.info.active = flags.contains(workspace::State::Active);
                tracked.info.urgent = flags.contains(workspace::State::Urgent);
                tracked.info.hidden = flags.contains(workspace::State::Hidden);
            }
            workspace::Event::Capabilities { capabilities } => {
                let capabilities =
                    workspace::WorkspaceCapabilities::from_bits_truncate(capabilities.into());
                tracked.info.can_activate =
                    capabilities.contains(workspace::WorkspaceCapabilities::Activate);
                tracked.info.can_deactivate =
                    capabilities.contains(workspace::WorkspaceCapabilities::Deactivate);
                tracked.info.can_remove =
                    capabilities.contains(workspace::WorkspaceCapabilities::Remove);
                tracked.info.can_assign =
                    capabilities.contains(workspace::WorkspaceCapabilities::Assign);
            }
            workspace::Event::Removed => {
                workspace.destroy();
                state.workspaces.remove(&workspace.id());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a Wayland connection; creates no surfaces and makes no workspace changes"]
    fn live_discovery_is_read_only() {
        let Some(monitor) = WorkspaceMonitor::connect().unwrap() else {
            eprintln!("the compositor does not advertise ext-workspace-v1");
            return;
        };
        assert!(monitor.is_active());
        let snapshot = monitor.snapshot();
        let ids: HashSet<_> = snapshot.workspaces.iter().map(|ws| ws.id).collect();
        assert_eq!(ids.len(), snapshot.workspaces.len());
        assert!(
            snapshot
                .groups
                .iter()
                .flat_map(|g| &g.workspaces)
                .all(|id| ids.contains(id))
        );
        eprintln!("the compositor advertises ext-workspace-v1; initial snapshot received");
    }
}
