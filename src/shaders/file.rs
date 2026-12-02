use super::{ShaderDiagnostic, ShaderSource};
use std::{
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
};

/// A WGSL file and its last successfully validated contents.
#[derive(Debug)]
pub struct ShaderFile {
    path: PathBuf,
    source: ShaderSource,
}

impl ShaderFile {
    /// Read and validate a UTF-8 WGSL file.
    ///
    /// A relative path is resolved against the working directory at open time.
    /// The path is retained without resolving symlinks, so reloading also
    /// handles editor saves that replace the file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ShaderFileError> {
        let path = path.as_ref();
        let path = std::path::absolute(path).map_err(|error| ShaderFileError::Read {
            path: path.to_owned(),
            error,
        })?;
        let source = read_wgsl(&path)?;
        let source = validate(&path, &source)?;
        Ok(Self { path, source })
    }

    /// The absolute path reread on each reload.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The last successfully validated source.
    pub fn source(&self) -> &ShaderSource {
        &self.source
    }

    /// Check the file again after a save or watcher notification.
    ///
    /// Returns `true` only when new contents are accepted. Identical contents
    /// skip validation. On either a read or validation error, [`Self::source`]
    /// continues returning the previous valid version.
    pub fn reload(&mut self) -> Result<bool, ShaderFileError> {
        let wgsl = read_wgsl(&self.path)?;
        if wgsl == self.source.wgsl() {
            return Ok(false);
        }
        self.source = validate(&self.path, &wgsl)?;
        Ok(true)
    }
}

fn read_wgsl(path: &Path) -> Result<String, ShaderFileError> {
    fs::read_to_string(path).map_err(|error| ShaderFileError::Read {
        path: path.to_owned(),
        error,
    })
}

fn validate(path: &Path, wgsl: &str) -> Result<ShaderSource, ShaderFileError> {
    ShaderSource::parse(wgsl).map_err(|diagnostic| ShaderFileError::InvalidSource {
        path: path.to_owned(),
        diagnostic,
    })
}

/// A failed read or validation of a WGSL file.
#[derive(Debug)]
#[non_exhaustive]
pub enum ShaderFileError {
    /// The file could not be read as UTF-8, or its path could not be resolved.
    Read {
        /// Path passed to the filesystem.
        path: PathBuf,
        /// The underlying filesystem or UTF-8 error.
        error: io::Error,
    },
    /// The file existed but did not validate.
    InvalidSource {
        /// Path of the invalid file.
        path: PathBuf,
        /// Diagnostic for the contents.
        diagnostic: ShaderDiagnostic,
    },
}

impl fmt::Display for ShaderFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, error } => write!(f, "read {}: {error}", path.display()),
            Self::InvalidSource { path, diagnostic } => {
                write!(f, "validate {}:\n{diagnostic}", path.display())
            }
        }
    }
}

impl Error for ShaderFileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read { error, .. } => Some(error),
            Self::InvalidSource { diagnostic, .. } => Some(diagnostic),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_preserves_last_good_source_and_recovers_after_a_failed_save() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("effect.wgsl");
        let first = "@compute @workgroup_size(1) fn first() {}";
        let next = "@compute @workgroup_size(1) fn next() {}";

        fs::write(&path, first).unwrap();
        let mut shader = ShaderFile::open(&path).unwrap();
        let snapshot = shader.source().clone();
        assert!(!shader.reload().unwrap());

        fs::write(&path, "not wgsl").unwrap();
        assert!(matches!(
            shader.reload(),
            Err(ShaderFileError::InvalidSource { .. })
        ));
        assert_eq!(shader.source().wgsl(), first);

        fs::remove_file(&path).unwrap();
        assert!(matches!(shader.reload(), Err(ShaderFileError::Read { .. })));
        assert_eq!(shader.source().wgsl(), first);

        fs::write(&path, next).unwrap();
        assert!(shader.reload().unwrap());
        assert_eq!(shader.source().entry_points()[0].name.as_ref(), "next");
        assert_eq!(snapshot.wgsl(), first);
    }
}
