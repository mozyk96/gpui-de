//! File-change notifications for shader and animation reload.
//!
//! [`FileWatch`] observes one path without polling the GPUI render loop. It
//! monitors the containing directory so editor saves that replace the file
//! continue to produce notifications.
//!
//! ```no_run
//! use glide_ui::{file_watch::FileWatch, shaders::ShaderFile};
//! use std::sync::mpsc;
//!
//! fn open(path: &str) -> glide_ui::gpui::Result<()> {
//!     let mut shader = ShaderFile::open(path)?;
//!     let (send, receive) = mpsc::channel();
//!     let _watch = FileWatch::new(shader.path(), move |event| {
//!         let _ = send.send(event);
//!     })?;
//!     // In an app, forward notifications to your editor task.
//!     receive.recv()??;
//!     shader.reload()?;
//!     Ok(())
//! }
//! ```

use notify::{
    Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
    event::{AccessKind, AccessMode, MetadataKind, ModifyKind},
};
use std::path::{Path, PathBuf};

/// An error from the native filesystem watcher.
pub use notify::Error as FileWatchError;

/// A file-change subscription that stops when dropped.
pub struct FileWatch {
    path: PathBuf,
    _watcher: RecommendedWatcher,
}

impl FileWatch {
    /// Watch for content changes and replacement of this file.
    ///
    /// The containing directory must exist. The file may be temporarily
    /// missing or invalid during an editor save. Read access is ignored,
    /// and a single save may generate more than one notification.
    ///
    /// The callback runs on the watcher thread. Keep it short, for example
    /// by sending a message to an editor task that calls reload. Backends can
    /// report errors after creation; those are delivered to the callback.
    pub fn new(
        path: impl AsRef<Path>,
        mut on_event: impl FnMut(Result<(), FileWatchError>) + Send + 'static,
    ) -> Result<Self, FileWatchError> {
        let path = path.as_ref();
        let name = path.file_name().ok_or_else(|| {
            FileWatchError::generic("expected a path with a filename").add_path(path.to_owned())
        })?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let parent = parent
            .canonicalize()
            .map_err(|error| FileWatchError::io(error).add_path(parent.to_owned()))?;
        let path = parent.join(name);
        let observed = path.clone();
        let mut watcher = notify::recommended_watcher(move |event| match event {
            Ok(event) if affects_file(&event, &observed) => on_event(Ok(())),
            Err(error) => on_event(Err(error)),
            _ => {}
        })?;
        watcher.watch(&parent, RecursiveMode::NonRecursive)?;
        Ok(Self {
            path,
            _watcher: watcher,
        })
    }

    /// The watched file, resolved against its canonical parent directory.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn affects_file(event: &Event, path: &Path) -> bool {
    if event.need_rescan() {
        return true;
    }
    let can_change_contents = match event.kind {
        EventKind::Access(AccessKind::Close(AccessMode::Write)) => true,
        EventKind::Access(_)
        | EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime)) => false,
        _ => true,
    };
    can_change_contents && (event.paths.is_empty() || event.paths.iter().any(|p| p == path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc, time::Duration};

    #[test]
    fn observes_atomic_replacement_without_watching_the_old_inode() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("shader.wgsl");
        let replacement = directory.path().join("save.tmp");
        fs::write(&file, "original").unwrap();
        fs::write(&replacement, "edited").unwrap();

        let (sender, receiver) = mpsc::channel();
        let watch = FileWatch::new(&file, move |event| {
            let _ = sender.send(event);
        })
        .unwrap();
        fs::rename(replacement, &file).unwrap();
        receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("file replacement notification")
            .unwrap();
        assert_eq!(fs::read_to_string(watch.path()).unwrap(), "edited");
    }
}
