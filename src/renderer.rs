//! Choose the graphics backend and GPU before the first window opens.
//!
//! Glide selects a backend once per process because GPUI shares its GPU device
//! between windows. Call [`select`] before [`crate::application`], or set the
//! same configuration with [`crate::LaunchOptions::renderer`] when using
//! [`crate::run`].
//!
//! ```no_run
//! use glide_ui::{
//!     LaunchOptions,
//!     renderer::RendererConfig,
//! };
//!
//! let options = LaunchOptions::new("Preview")
//!     .renderer(RendererConfig::vulkan().device_name("RADV"));
//! # let _ = options;
//! ```
//!
//! Use [`crate::try_run`] on desktop to handle startup failures. An explicit
//! backend, GPU name, or GPU ID is never replaced silently. `Auto` retains the
//! platform preference order.

use std::{
    fmt, io,
    path::Path,
    sync::{Mutex, OnceLock},
};

/// A graphics backend that can be requested at startup.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[non_exhaustive]
pub enum Backend {
    /// Keep the platform's preferred order.
    #[default]
    Auto,
    /// Vulkan.
    Vulkan,
    /// OpenGL or OpenGL ES through WGPU's GL backend.
    OpenGl,
    /// Direct3D 12.
    DirectX12,
    /// Metal.
    Metal,
    /// WebGPU in the browser.
    WebGpu,
}

impl Backend {
    /// A stable, lowercase name suitable for command-line flags and metrics.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Vulkan => "vulkan",
            Self::OpenGl => "opengl",
            Self::DirectX12 => "directx12",
            Self::Metal => "metal",
            Self::WebGpu => "webgpu",
        }
    }

    /// Parse the short names accepted by [`Self::name`] and the Gallery flags.
    pub fn parse(name: &str) -> Result<Self, RendererError> {
        match name.trim().to_ascii_lowercase().as_str() {
            "auto" | "default" => Ok(Self::Auto),
            "vulkan" | "vk" => Ok(Self::Vulkan),
            "opengl" | "gl" | "gles" | "opengl-es" => Ok(Self::OpenGl),
            "directx12" | "dx12" | "d3d12" => Ok(Self::DirectX12),
            "metal" => Ok(Self::Metal),
            "webgpu" | "web-gpu" => Ok(Self::WebGpu),
            other => Err(RendererError::UnknownBackend(other.to_owned())),
        }
    }

    /// Whether this process can honour an explicit request for this backend.
    pub const fn is_supported(self) -> bool {
        match self {
            Self::Auto => true,
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            Self::Vulkan | Self::OpenGl => true,
            #[cfg(target_os = "windows")]
            Self::DirectX12 => true,
            #[cfg(target_vendor = "apple")]
            Self::Metal => true,
            #[cfg(target_family = "wasm")]
            Self::WebGpu => true,
            _ => false,
        }
    }

    /// Backends worth probing on this host. `Auto` expands to every backend
    /// Glide can initialize.
    pub fn candidates(self) -> &'static [Self] {
        match self {
            Self::Auto => {
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                {
                    &[Self::Vulkan, Self::OpenGl]
                }
                #[cfg(target_os = "windows")]
                {
                    &[Self::DirectX12]
                }
                #[cfg(target_vendor = "apple")]
                {
                    &[Self::Metal]
                }
                #[cfg(target_family = "wasm")]
                {
                    &[Self::WebGpu]
                }
                #[cfg(not(any(
                    target_os = "linux",
                    target_os = "freebsd",
                    target_os = "windows",
                    target_vendor = "apple",
                    target_family = "wasm"
                )))]
                {
                    &[Self::Auto]
                }
            }
            Self::Vulkan => &[Self::Vulkan],
            Self::OpenGl => &[Self::OpenGl],
            Self::DirectX12 => &[Self::DirectX12],
            Self::Metal => &[Self::Metal],
            Self::WebGpu => &[Self::WebGpu],
        }
    }
}

/// How to choose an adapter when several GPUs are available.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[non_exhaustive]
pub enum Gpu {
    /// Keep the platform's adaptive preference, which favours the display's
    /// compositor GPU and then a discrete adapter.
    #[default]
    Auto,
    /// Prefer a discrete adapter.
    HighPerformance,
    /// Prefer an integrated adapter to reduce power use.
    LowPower,
    /// Match the adapter name, case-insensitively. A substring is accepted.
    Name(String),
    /// Match the PCI device ID reported by the adapter, in hexadecimal or
    /// decimal. For example `0x1638` or `5672`.
    AdapterId(u32),
}

impl Gpu {
    /// Parse `auto`, `high`, `low`, `name:<text>`, `id:<number>`, or a bare
    /// adapter name.
    pub fn parse(value: &str) -> Result<Self, RendererError> {
        let value = value.trim();
        let (tag, rest) = match value.split_once(':') {
            Some((tag, rest)) => (Some(tag.to_ascii_lowercase()), rest.trim()),
            None => (None, value),
        };
        match (tag.as_deref(), rest.to_ascii_lowercase().as_str()) {
            (_, "auto" | "default") => Ok(Self::Auto),
            (_, "high" | "high-performance" | "performance" | "discrete") => {
                Ok(Self::HighPerformance)
            }
            (_, "low" | "low-power" | "integrated") => Ok(Self::LowPower),
            (Some("id"), _) => parse_id(rest).map(Self::AdapterId),
            (Some("name"), _) => Ok(Self::Name(rest.to_owned())),
            (None, _) if value.is_empty() => Err(RendererError::UnknownGpu(String::new())),
            (None, _) => Ok(Self::Name(value.to_owned())),
            (Some(other), _) => Err(RendererError::UnknownGpu(format!("{other}:{rest}"))),
        }
    }

    /// The preference passed to WGPU for adaptive selection.
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub(crate) const fn preference(&self) -> GpuPreference {
        match self {
            Self::LowPower => GpuPreference::LowPower,
            Self::HighPerformance => GpuPreference::HighPerformance,
            _ => GpuPreference::Auto,
        }
    }

    /// Whether an adapter with this name and PCI device ID satisfies the
    /// selection. Preferences accept every adapter.
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub(crate) fn matches(&self, name: &str, device: u32) -> bool {
        match self {
            Self::Auto | Self::HighPerformance | Self::LowPower => true,
            Self::Name(needle) => name
                .to_ascii_lowercase()
                .contains(&needle.trim().to_ascii_lowercase()),
            Self::AdapterId(id) => device == *id,
        }
    }
}

/// The WGPU power preference used for adaptive selection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub(crate) enum GpuPreference {
    #[default]
    Auto,
    HighPerformance,
    LowPower,
}

/// A complete renderer request. It is applied once, before the GPU context is
/// created.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct RendererConfig {
    /// Graphics API to initialize.
    pub backend: Backend,
    /// Adapter selection policy.
    pub gpu: Gpu,
}

impl RendererConfig {
    /// Keep the platform preference for both the backend and the adapter.
    pub const fn auto() -> Self {
        Self {
            backend: Backend::Auto,
            gpu: Gpu::Auto,
        }
    }

    /// Request Vulkan.
    pub const fn vulkan() -> Self {
        Self {
            backend: Backend::Vulkan,
            gpu: Gpu::Auto,
        }
    }

    /// Request OpenGL or OpenGL ES.
    pub const fn opengl() -> Self {
        Self {
            backend: Backend::OpenGl,
            gpu: Gpu::Auto,
        }
    }

    /// Request Direct3D 12.
    pub const fn directx12() -> Self {
        Self {
            backend: Backend::DirectX12,
            gpu: Gpu::Auto,
        }
    }

    /// Request Metal.
    pub const fn metal() -> Self {
        Self {
            backend: Backend::Metal,
            gpu: Gpu::Auto,
        }
    }

    /// Request WebGPU.
    pub const fn webgpu() -> Self {
        Self {
            backend: Backend::WebGpu,
            gpu: Gpu::Auto,
        }
    }

    /// Replace the backend while preserving the GPU selection.
    pub fn backend(mut self, backend: Backend) -> Self {
        self.backend = backend;
        self
    }

    /// Replace the GPU selection.
    pub fn gpu(mut self, gpu: Gpu) -> Self {
        self.gpu = gpu;
        self
    }

    /// Prefer the fastest adapter.
    pub fn high_performance(self) -> Self {
        self.gpu(Gpu::HighPerformance)
    }

    /// Prefer the lowest-power adapter.
    pub fn low_power(self) -> Self {
        self.gpu(Gpu::LowPower)
    }

    /// Select an adapter by (part of) its name.
    pub fn device_name(self, name: impl Into<String>) -> Self {
        self.gpu(Gpu::Name(name.into()))
    }

    /// Select an adapter by its PCI device ID.
    pub fn adapter_id(self, id: u32) -> Self {
        self.gpu(Gpu::AdapterId(id))
    }

    /// Check that this host can honour the request.
    pub fn validate(&self) -> Result<(), RendererError> {
        if !self.backend.is_supported() {
            return Err(RendererError::UnsupportedBackend {
                backend: self.backend,
                platform: std::env::consts::OS,
            });
        }
        if !cfg!(any(target_os = "linux", target_os = "freebsd")) && self.gpu != Gpu::Auto {
            return Err(RendererError::UnsupportedGpu(std::env::consts::OS));
        }
        if matches!(&self.gpu, Gpu::Name(name) if name.trim().is_empty()) {
            return Err(RendererError::UnknownGpu(String::new()));
        }
        Ok(())
    }
}

/// A snapshot of an adapter that can be shown in settings or the Gallery.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuInfo {
    /// Adapter name reported by the driver.
    pub name: String,
    /// PCI vendor ID.
    pub vendor: u32,
    /// PCI device ID.
    pub device: u32,
    /// Broad adapter class.
    pub kind: GpuKind,
    /// Driver name and version, when reported.
    pub driver: String,
    /// Additional driver detail, when reported.
    pub driver_info: String,
}

impl GpuInfo {
    /// A short label such as `AMD Radeon (Integrated GPU, 0x1638)`.
    pub fn label(&self) -> String {
        format!("{} ({}, {:#06x})", self.name, self.kind.name(), self.device)
    }
}

/// The class of a graphics adapter.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[non_exhaustive]
pub enum GpuKind {
    /// A discrete GPU.
    Discrete,
    /// An integrated GPU.
    Integrated,
    /// A virtual GPU.
    Virtual,
    /// A software rasterizer.
    Software,
    /// The driver did not classify the adapter.
    Other,
}

impl GpuKind {
    /// A stable, human-readable name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Discrete => "Discrete GPU",
            Self::Integrated => "Integrated GPU",
            Self::Virtual => "Virtual GPU",
            Self::Software => "Software",
            Self::Other => "GPU",
        }
    }
}

/// The active renderer and adapter of a Glide window.
#[derive(Clone, Debug, PartialEq)]
pub struct RendererInfo {
    /// The graphics API in use.
    pub backend: Backend,
    /// The adapter in use.
    pub gpu: GpuInfo,
}

impl RendererInfo {
    /// Read the active backend and adapter from a window created by Glide.
    ///
    /// Returns `None` for windows created with the upstream GPUI platform or
    /// for targets where Glide does not own the WGPU context.
    #[cfg(not(target_family = "wasm"))]
    pub fn for_window(window: &crate::gpui::Window) -> Option<Self> {
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        {
            let handle = window
                .gpu_context_info()?
                .downcast::<crate::native::renderer::WgpuContextHandle>()
                .ok()?;
            Some(Self::from_wgpu(handle.adapter_info(), handle.backend()))
        }
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        {
            let _ = window;
            None
        }
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn from_wgpu(
        info: &crate::shaders::preview::wgpu::AdapterInfo,
        backend: crate::native::renderer::WgpuBackend,
    ) -> Self {
        use crate::native::renderer::WgpuBackend;
        use crate::shaders::preview::wgpu;
        let backend = match backend {
            WgpuBackend::Native(wgpu::Backend::Vulkan) => Backend::Vulkan,
            WgpuBackend::Native(wgpu::Backend::Gl) | WgpuBackend::Gl => Backend::OpenGl,
            WgpuBackend::Native(wgpu::Backend::Dx12) => Backend::DirectX12,
            WgpuBackend::Native(wgpu::Backend::Metal) => Backend::Metal,
            WgpuBackend::BrowserWebGpu => Backend::WebGpu,
            WgpuBackend::Native(other) => {
                let _ = other;
                Backend::Auto
            }
        };
        Self {
            backend,
            gpu: GpuInfo {
                name: info.name.clone(),
                vendor: info.vendor,
                device: info.device,
                kind: gpu_kind(info.device_type),
                driver: info.driver.clone(),
                driver_info: info.driver_info.clone(),
            },
        }
    }
}

/// One adapter discovered during a capability probe.
#[derive(Clone, Debug, PartialEq)]
pub struct RendererCandidate {
    /// The backend that discovered this adapter.
    pub backend: Backend,
    /// The adapter.
    pub gpu: GpuInfo,
}

/// List adapters without creating a device or a window.
///
/// Probing is available on Linux and FreeBSD, where Glide owns the WGPU
/// context. Other targets return an empty list because their platform
/// controls adapter discovery.
pub fn available() -> Result<Vec<RendererCandidate>, RendererError> {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        use crate::shaders::preview::wgpu;

        let mut candidates = Vec::new();
        for backend in [Backend::Vulkan, Backend::OpenGl] {
            let wgpu_backend = match backend {
                Backend::Vulkan => wgpu::Backends::VULKAN,
                Backend::OpenGl => wgpu::Backends::GL,
                _ => continue,
            };
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu_backend,
                flags: wgpu::InstanceFlags::default(),
                memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
                backend_options: wgpu::BackendOptions::default(),
                display: None,
            });
            let adapters = pollster::block_on(instance.enumerate_adapters(wgpu_backend));
            for adapter in adapters {
                let info = adapter.get_info();
                candidates.push(RendererCandidate {
                    backend,
                    gpu: GpuInfo {
                        name: info.name,
                        vendor: info.vendor,
                        device: info.device,
                        kind: gpu_kind(info.device_type),
                        driver: info.driver,
                        driver_info: info.driver_info,
                    },
                });
            }
        }
        Ok(candidates)
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        Ok(Vec::new())
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn gpu_kind(kind: crate::shaders::preview::wgpu::DeviceType) -> GpuKind {
    use crate::shaders::preview::wgpu;
    match kind {
        wgpu::DeviceType::DiscreteGpu => GpuKind::Discrete,
        wgpu::DeviceType::IntegratedGpu => GpuKind::Integrated,
        wgpu::DeviceType::VirtualGpu => GpuKind::Virtual,
        wgpu::DeviceType::Cpu => GpuKind::Software,
        _ => GpuKind::Other,
    }
}

/// Store the process-wide renderer request. Call before [`crate::application`].
///
/// A different request returns [`RendererError::AlreadyInitialized`] after
/// the first GPU context has been created.
pub fn select(config: RendererConfig) -> Result<(), RendererError> {
    config.validate()?;
    let mut selected = selection()
        .lock()
        .expect("renderer selection lock poisoned");
    if selected.locked {
        return if selected.config == config {
            Ok(())
        } else {
            Err(RendererError::AlreadyInitialized)
        };
    }
    selected.config = config;
    Ok(())
}

/// The configuration that will be used, or the one already in use.
pub fn selected() -> RendererConfig {
    selection()
        .lock()
        .expect("renderer selection lock poisoned")
        .config
        .clone()
}

/// Mark the selection as applied. Called when the first window's GPU context
/// is created; later calls to [`select`] fail instead of appearing to work.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub(crate) fn lock_selection() {
    selection()
        .lock()
        .expect("renderer selection lock poisoned")
        .locked = true;
}

/// Return the configured request to the native backend.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub(crate) fn request() -> RendererConfig {
    selected()
}

/// Save a request as JSON for a supervising process or the Gallery restart.
pub fn save(path: impl AsRef<Path>, config: &RendererConfig) -> Result<(), RendererError> {
    use io::Write as _;

    config.validate()?;
    let path = path.as_ref();
    let text = serde_json::to_vec_pretty(config).map_err(RendererError::Serde)?;
    let write_error = |error| RendererError::Write {
        path: path.to_owned(),
        error,
    };
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(write_error)?;
    file.write_all(&text).map_err(write_error)?;
    file.persist(path)
        .map_err(|error| write_error(error.error))?;
    Ok(())
}

/// Load a request saved with [`save`]. Missing files return `None`.
pub fn load(path: impl AsRef<Path>) -> Result<Option<RendererConfig>, RendererError> {
    let path = path.as_ref();
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(RendererError::Serde),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(RendererError::Read {
            path: path.to_owned(),
            error,
        }),
    }
}

struct Selection {
    config: RendererConfig,
    locked: bool,
}

static SELECTION: OnceLock<Mutex<Selection>> = OnceLock::new();

fn selection() -> &'static Mutex<Selection> {
    SELECTION.get_or_init(|| {
        Mutex::new(Selection {
            config: RendererConfig::auto(),
            locked: false,
        })
    })
}

fn parse_id(value: &str) -> Result<u32, RendererError> {
    let value = value.trim();
    let parsed = if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16)
    } else {
        value.parse()
    };
    parsed.map_err(|_| RendererError::UnknownGpu(value.to_owned()))
}

/// A renderer configuration, probe, or persistence error.
#[derive(Debug)]
#[non_exhaustive]
pub enum RendererError {
    /// The requested backend is not available on this platform.
    UnsupportedBackend {
        /// The requested backend.
        backend: Backend,
        /// The host platform.
        platform: &'static str,
    },
    /// GPU selection is controlled by the upstream platform.
    UnsupportedGpu(&'static str),
    /// The request cannot be changed after a GPU context exists.
    AlreadyInitialized,
    /// An unparseable backend name.
    UnknownBackend(String),
    /// An unparseable GPU selector.
    UnknownGpu(String),
    /// A saved configuration could not be read.
    Read {
        /// The requested file.
        path: std::path::PathBuf,
        /// The filesystem error.
        error: io::Error,
    },
    /// A saved configuration could not be written.
    Write {
        /// The requested file.
        path: std::path::PathBuf,
        /// The filesystem error.
        error: io::Error,
    },
    /// The configuration was not valid JSON.
    Serde(serde_json::Error),
}

impl fmt::Display for RendererError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedBackend { backend, platform } => write!(
                formatter,
                "the {} backend is not supported on {platform}; Glide never substitutes a different backend",
                backend.name()
            ),
            Self::AlreadyInitialized => {
                formatter.write_str("the renderer was already initialized; restart to change it")
            }
            Self::UnsupportedGpu(platform) => {
                write!(
                    formatter,
                    "explicit GPU selection is not supported on {platform}"
                )
            }
            Self::UnknownBackend(name) => write!(formatter, "unknown renderer backend '{name}'"),
            Self::UnknownGpu(name) => write!(formatter, "unknown GPU selector '{name}'"),
            Self::Read { path, error } => {
                write!(
                    formatter,
                    "read renderer configuration {}: {error}",
                    path.display()
                )
            }
            Self::Write { path, error } => {
                write!(
                    formatter,
                    "write renderer configuration {}: {error}",
                    path.display()
                )
            }
            Self::Serde(error) => write!(formatter, "invalid renderer configuration: {error}"),
        }
    }
}

impl std::error::Error for RendererError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { error, .. } | Self::Write { error, .. } => Some(error),
            Self::Serde(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_backends_and_gpu_selectors() {
        assert_eq!(Backend::parse("GL").unwrap(), Backend::OpenGl);
        assert_eq!(Backend::parse("dx12").unwrap(), Backend::DirectX12);
        assert_eq!(Gpu::parse("high").unwrap(), Gpu::HighPerformance);
        assert_eq!(Gpu::parse("LOW").unwrap(), Gpu::LowPower);
        assert_eq!(Gpu::parse("id:0x1638").unwrap(), Gpu::AdapterId(0x1638));
        assert_eq!(
            Gpu::parse("name:Radeon").unwrap(),
            Gpu::Name("Radeon".into())
        );
        assert!(matches!(
            Gpu::parse("Radeon"),
            Ok(Gpu::Name(name)) if name == "Radeon"
        ));
    }

    #[test]
    fn an_explicit_unsupported_backend_is_an_error() {
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        {
            let error = RendererConfig::metal().validate().unwrap_err();
            assert!(matches!(
                error,
                RendererError::UnsupportedBackend {
                    backend: Backend::Metal,
                    ..
                }
            ));
        }
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        {
            assert!(RendererConfig::vulkan().validate().is_ok());
            assert!(RendererConfig::opengl().validate().is_ok());
            assert!(RendererConfig::metal().validate().is_err());
            assert!(RendererConfig::directx12().validate().is_err());
            assert!(RendererConfig::webgpu().validate().is_err());
        }
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    #[test]
    fn saved_configuration_round_trips() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("renderer.json");
        let config = RendererConfig::vulkan()
            .device_name("RADV")
            .high_performance();
        save(&path, &config).unwrap();
        assert_eq!(load(&path).unwrap(), Some(config));
        assert!(
            load(directory.path().join("missing.json"))
                .unwrap()
                .is_none()
        );
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    #[test]
    #[ignore = "requires a GPU and graphics drivers"]
    fn probes_backends_and_adapters_without_a_window() {
        let candidates = available().expect("adapter probe");
        assert!(!candidates.is_empty(), "expected at least one adapter");
        for candidate in &candidates {
            println!(
                "{} · {} · {:?} · vendor {:#06x} · device {:#06x} · {}",
                candidate.backend.name(),
                candidate.gpu.name,
                candidate.gpu.kind,
                candidate.gpu.vendor,
                candidate.gpu.device,
                candidate.gpu.driver
            );
            assert!(candidate.backend.is_supported());
            assert!(!candidate.gpu.name.is_empty());
        }
    }
}
