mod project;

use anyhow::{Context, Result, bail};
use glide_ui::{Backend, Gpu, RendererConfig, renderer};
use std::{
    env,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

const HELP: &str = "\
Glide — Rust UI development

Usage:
  glide new PATH [--template minimal|desktop|mobile] [--glide-path PATH]
  glide init [PATH] [--glide-path PATH]
  glide run [--renderer BACKEND] [--gpu SELECTOR] [--target TRIPLE] [--no-reload] [-- ARGS]
  glide build [--target TRIPLE]
  glide check [--target TRIPLE]
  glide fmt [--check]
  glide doctor [--renderer BACKEND] [--gpu SELECTOR]

Run, build, check and fmt accept --manifest-path PATH. Run, build and check accept
--bin NAME; build and check accept --lib. Use --version to print the CLI version.";

fn main() -> ExitCode {
    match execute(env::args_os().skip(1)) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("glide: {error:#}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Default)]
struct Options {
    path: Option<PathBuf>,
    manifest: Option<PathBuf>,
    glide_path: Option<PathBuf>,
    template: Option<String>,
    target: Option<OsString>,
    bin: Option<OsString>,
    lib: bool,
    backend: Option<Backend>,
    gpu: Option<Gpu>,
    no_reload: bool,
    check_format: bool,
    app_args: Vec<OsString>,
}

fn execute(mut args: impl Iterator<Item = OsString>) -> Result<ExitCode> {
    let command = args.next().unwrap_or_else(|| "--help".into());
    let command = command.to_str().context("command must be valid UTF-8")?;
    if matches!(command, "--version" | "-V") {
        println!("glide {}", env!("CARGO_PKG_VERSION"));
        return Ok(ExitCode::SUCCESS);
    }
    if matches!(command, "--help" | "-h" | "help") {
        println!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    if !matches!(
        command,
        "new" | "init" | "run" | "build" | "check" | "fmt" | "doctor"
    ) {
        bail!("unknown command '{command}'; see glide --help");
    }
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        if arg == "--help" || arg == "-h" {
            println!("{HELP}");
            return Ok(ExitCode::SUCCESS);
        }
        let mut value = || {
            args.next()
                .with_context(|| format!("{} needs a value", arg.to_string_lossy()))
        };
        let mut text = || {
            value()?
                .into_string()
                .map_err(|_| anyhow::anyhow!("option value must be UTF-8"))
        };
        match arg.to_str() {
            Some("--template") if command == "new" => options.template = Some(text()?),
            Some("--glide-path") if matches!(command, "new" | "init") => {
                options.glide_path = Some(value()?.into())
            }
            Some("--manifest-path") if matches!(command, "run" | "build" | "check" | "fmt") => {
                options.manifest = Some(value()?.into())
            }
            Some("--target") if matches!(command, "run" | "build" | "check") => {
                options.target = Some(value()?)
            }
            Some("--bin") if matches!(command, "run" | "build" | "check") => {
                options.bin = Some(value()?)
            }
            Some("--lib") if matches!(command, "build" | "check") => options.lib = true,
            Some("--renderer") if matches!(command, "run" | "doctor") => {
                options.backend = Some(Backend::parse(&text()?)?)
            }
            Some("--gpu") if matches!(command, "run" | "doctor") => {
                options.gpu = Some(Gpu::parse(&text()?)?)
            }
            Some("--no-reload") if command == "run" => options.no_reload = true,
            Some("--check") if command == "fmt" => options.check_format = true,
            Some("--") if command == "run" => {
                options.app_args = args.collect();
                break;
            }
            _ if matches!(command, "new" | "init")
                && options.path.is_none()
                && !arg.to_string_lossy().starts_with('-') =>
            {
                options.path = Some(arg.into());
            }
            _ => bail!(
                "invalid argument '{}' for glide {command}",
                arg.to_string_lossy()
            ),
        }
    }

    match command {
        "new" => project::new(
            &options.path.context("glide new needs a project path")?,
            options.template.as_deref().unwrap_or("minimal"),
            options.glide_path.as_deref(),
        )?,
        "init" => project::init(
            options.path.as_deref().unwrap_or(Path::new(".")),
            options.glide_path.as_deref(),
        )?,
        "doctor" => return doctor(options),
        _ => return project_command(command, options),
    }
    Ok(ExitCode::SUCCESS)
}

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn project_command(command: &str, options: Options) -> Result<ExitCode> {
    let manifest = project::manifest(options.manifest.as_deref())?;
    let root = manifest
        .parent()
        .context("manifest has no parent directory")?;
    if matches!(command, "check" | "build" | "fmt") {
        project::gld(root, command == "fmt", options.check_format)?;
    }
    let mut cargo = cargo();
    cargo
        .current_dir(root)
        .args([command, "--manifest-path"])
        .arg(&manifest);
    if let Some(target) = &options.target {
        cargo.arg("--target").arg(target);
    }
    let android = options
        .target
        .as_deref()
        .and_then(OsStr::to_str)
        .is_some_and(|target| target.ends_with("android") || target.ends_with("androideabi"));
    match command {
        "run" if android => {
            bail!("Android requires an Activity host; use glide build --lib --target TRIPLE")
        }
        "run" => {
            if let Some(backend) = options.backend {
                cargo.env("GLIDE_RENDERER", backend.name());
            }
            if let Some(gpu) = options.gpu {
                cargo.env("GLIDE_GPU", gpu_argument(gpu)?);
            }
            cargo.env(
                "GLIDE_HOT_RELOAD",
                if options.no_reload { "0" } else { "1" },
            );
        }
        "build" => {
            cargo.arg("--release");
        }
        "fmt" if options.check_format => {
            cargo.arg("--check");
        }
        _ => {}
    }
    if options.lib {
        cargo.arg("--lib");
    }
    if let Some(bin) = options.bin {
        cargo.arg("--bin").arg(bin);
    }
    if !options.app_args.is_empty() {
        cargo.arg("--").args(options.app_args);
    }
    status(&mut cargo)
}

fn gpu_argument(gpu: Gpu) -> Result<String> {
    Ok(match gpu {
        Gpu::Auto => "auto".into(),
        Gpu::HighPerformance => "high".into(),
        Gpu::LowPower => "low".into(),
        Gpu::Name(name) => format!("name:{name}"),
        Gpu::AdapterId(id) => format!("id:{id}"),
        _ => bail!("unknown GPU selector"),
    })
}

fn status(command: &mut Command) -> Result<ExitCode> {
    let status = command
        .status()
        .with_context(|| format!("start {command:?}"))?;
    Ok(status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from))
}

fn doctor(options: Options) -> Result<ExitCode> {
    println!(
        "Glide {} on {}/{}",
        env!("CARGO_PKG_VERSION"),
        env::consts::OS,
        env::consts::ARCH
    );
    let mut ready = true;
    for (name, mut command) in [
        ("Cargo", cargo()),
        (
            "Rust",
            Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into())),
        ),
        ("rustfmt", Command::new("rustfmt")),
    ] {
        match command.arg("--version").output() {
            Ok(output) if output.status.success() => {
                print!("{name}: {}", String::from_utf8_lossy(&output.stdout))
            }
            Ok(output) => {
                eprintln!("{name}: {}", String::from_utf8_lossy(&output.stderr).trim());
                ready = false;
            }
            Err(error) => {
                eprintln!("{name}: {error}");
                ready = false;
            }
        }
    }
    if cfg!(any(target_os = "linux", target_os = "freebsd")) {
        for name in ["WAYLAND_DISPLAY", "DISPLAY"] {
            println!("{name}: {}", env::var(name).as_deref().unwrap_or("(unset)"));
        }
        for package in ["fontconfig", "xkbcommon", "xkbcommon-x11", "xcb"] {
            match Command::new("pkg-config")
                .args(["--modversion", package])
                .output()
            {
                Ok(output) if output.status.success() => {
                    print!("{package}: {}", String::from_utf8_lossy(&output.stdout))
                }
                _ => {
                    eprintln!("{package}: unavailable through pkg-config");
                    ready = false;
                }
            }
        }
        println!("Scene Liquid Glass and WGSL effects require a Glide WGPU window.");
    } else {
        println!(
            "Application windows use the upstream platform; Glide's WGPU scene renderer is unavailable."
        );
    }
    let config = RendererConfig::auto()
        .backend(options.backend.unwrap_or_default())
        .gpu(options.gpu.unwrap_or_default());
    config.validate()?;
    let adapters = renderer::available()?;
    let adapters: Vec<_> = adapters
        .into_iter()
        .filter(|adapter| {
            (config.backend == Backend::Auto || config.backend == adapter.backend)
                && match &config.gpu {
                    Gpu::Name(name) => adapter
                        .gpu
                        .name
                        .to_lowercase()
                        .contains(&name.to_lowercase()),
                    Gpu::AdapterId(id) => adapter.gpu.device == *id,
                    _ => true,
                }
        })
        .collect();
    if adapters.is_empty() {
        println!("No adapters reported by Glide's headless WGPU probe.");
        ready &= !cfg!(any(target_os = "linux", target_os = "freebsd"));
    }
    for adapter in adapters {
        println!(
            "{}: {} [{}]",
            adapter.backend.name(),
            adapter.gpu.label(),
            adapter.gpu.driver
        );
    }
    println!("Adapter discovery does not test window presentation.");
    Ok(if ready {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
