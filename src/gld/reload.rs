use super::{Diagnostic, Document, View};
use crate::{file_watch::FileWatch, gpui::Context};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

impl View {
    /// Reload a disk document when its entry or imports change.
    ///
    /// Call this from the view's GPUI constructor. It immediately loads the
    /// entry and starts watching it. Failed edits are reported to `on_error`
    /// on the UI thread and leave the previous document and Rust state intact.
    /// A successful call replaces any previous reload subscription.
    pub fn hot_reload(
        &mut self,
        path: impl AsRef<Path>,
        cx: &mut Context<Self>,
        mut on_error: impl FnMut(Diagnostic) + 'static,
    ) -> Result<(), Diagnostic> {
        let path =
            std::path::absolute(path.as_ref()).map_err(|error| path_error(path.as_ref(), error))?;
        let (changed, receive) = async_channel::bounded(1);
        let (errors, receive_errors) = async_channel::unbounded();
        let mut watches = Watches {
            files: BTreeMap::new(),
            accepted: BTreeSet::new(),
            changed,
            errors,
        };
        let (document, paths) = watches.load(&path)?;
        self.replace_document(document, cx)?;
        watches.accept(paths);
        let watch_task = cx.spawn(async move |view, cx| {
            while receive.recv().await.is_ok() {
                while let Ok(error) = receive_errors.try_recv() {
                    on_error(error);
                }
                let candidate = watches.load(&path);
                if view
                    .update(cx, |view, cx| {
                        let result = candidate.and_then(|(document, paths)| {
                            view.replace_document(document, cx)?;
                            watches.accept(paths);
                            Ok(())
                        });
                        if let Err(error) = result {
                            on_error(error);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.watch = Some(watch_task);
        Ok(())
    }

    /// Stop watching the entry point and its imports.
    pub fn stop_hot_reload(&mut self) {
        self.watch = None;
    }
}

struct Watches {
    files: BTreeMap<PathBuf, FileWatch>,
    accepted: BTreeSet<PathBuf>,
    changed: async_channel::Sender<()>,
    errors: async_channel::Sender<Diagnostic>,
}

impl Watches {
    fn load(&mut self, entry: &Path) -> Result<(Document, BTreeSet<PathBuf>), Diagnostic> {
        loop {
            let (document, paths) = tracked_load(entry);
            let mut added = false;
            for path in &paths {
                if !self.files.contains_key(path) {
                    self.add(path)?;
                    added = true;
                }
            }
            if !added {
                self.files
                    .retain(|path, _| self.accepted.contains(path) || paths.contains(path));
                return Ok((document?, paths));
            }
            // A save can land between reading an import and subscribing to it.
            // Only accept a read with every relevant watch already installed.
        }
    }

    fn add(&mut self, path: &Path) -> Result<(), Diagnostic> {
        let changed = self.changed.clone();
        let errors = self.errors.clone();
        let observed = path.to_path_buf();
        let watch = FileWatch::new(path, move |event| {
            if let Err(error) = event {
                let _ = errors.try_send(path_error(&observed, error));
            }
            let _ = changed.try_send(());
        })
        .map_err(|error| path_error(path, error))?;
        self.files.insert(path.to_path_buf(), watch);
        Ok(())
    }

    fn accept(&mut self, paths: BTreeSet<PathBuf>) {
        self.files.retain(|path, _| paths.contains(path));
        self.accepted = paths;
    }
}

fn tracked_load(entry: &Path) -> (Result<Document, Diagnostic>, BTreeSet<PathBuf>) {
    let paths = RefCell::new(BTreeSet::new());
    let result = Document::from_sources(
        entry,
        |path| std::fs::read_to_string(path).map_err(|error| error.to_string()),
        |path| {
            let mut paths = paths.borrow_mut();
            if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
                if let Ok(parent) = parent.canonicalize() {
                    paths.insert(parent.join(name));
                } else if let Some(existing) = parent.ancestors().find(|parent| parent.is_dir()) {
                    // Watch for the highest missing directory so creating a
                    // new import directory can recover without another edit.
                    if let Ok(relative) = parent.strip_prefix(existing)
                        && let Some(first) = relative.components().next()
                        && let Ok(existing) = existing.canonicalize()
                    {
                        paths.insert(existing.join(first));
                    }
                }
            }
            let target = path.canonicalize().map_err(|error| error.to_string())?;
            paths.insert(target.clone());
            Ok(target)
        },
    );
    (result, paths.into_inner())
}

fn path_error(path: &Path, error: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::new(&path.to_string_lossy(), 1, 1, error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reload_watches_a_new_import_even_if_the_first_edit_is_incomplete() {
        let directory = tempfile::tempdir().unwrap();
        let entry = directory.path().join("entry.gld");
        let part = directory.path().join("part.gld");
        fs::write(&entry, "Text { text: \"Old\" }").unwrap();
        let (changed, receive) = async_channel::bounded(1);
        let (errors, _) = async_channel::unbounded();
        let mut watches = Watches {
            files: BTreeMap::new(),
            accepted: BTreeSet::new(),
            changed,
            errors,
        };
        assert!(watches.load(&entry).is_ok());

        fs::write(&entry, "import \"part.gld\" Card {}").unwrap();
        assert!(watches.load(&entry).is_err());
        assert!(watches.files.contains_key(&part));
        while receive.try_recv().is_ok() {}

        fs::write(&part, "component Card { Text { text: \"New\" } }").unwrap();
        let (document, paths) = watches.load(&entry).unwrap();
        assert_eq!(paths.len(), 2);
        let node = document
            .resolve(
                &super::super::State::new(),
                super::super::Viewport::new(640., 480.),
                None,
            )
            .unwrap();
        assert_eq!(node.properties()["text"], super::super::Value::from("New"));
    }
}
