use crate::{cargo, status};
use anyhow::{Context, Result, bail, ensure};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
};
use tempfile::NamedTempFile;
use toml_edit::{DocumentMut, InlineTable, Item, Value};

const MINIMAL_UI: &str = include_str!("../templates/minimal/main.gld");
const MINIMAL_MAIN: &str = include_str!("../templates/minimal/main.rs");
const DESKTOP_UI: &str = include_str!("../templates/desktop/main.gld");
const DESKTOP_MAIN: &str = include_str!("../templates/desktop/main.rs");
const MOBILE_UI: &str = include_str!("../templates/mobile/main.gld");
const MOBILE_MAIN: &str = include_str!("../templates/mobile/main.rs");
const MOBILE_LIB: &str = include_str!("../templates/mobile/lib.rs");

pub fn new(path: &Path, template: &str, glide_path: Option<&Path>) -> Result<()> {
    let (main, ui) = match template {
        "minimal" => (MINIMAL_MAIN, MINIMAL_UI),
        "desktop" => (DESKTOP_MAIN, DESKTOP_UI),
        "mobile" => (MOBILE_MAIN, MOBILE_UI),
        _ => bail!("unknown template '{template}'; choose minimal, desktop or mobile"),
    };
    let path = std::path::absolute(path)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .context("use a UTF-8 Cargo package name")?;
    let dependency = dependency(glide_path)?;
    let parent = path.parent().context("project directory needs a parent")?;
    // Prepare the complete project on the same filesystem before creating its final path.
    let stage = tempfile::tempdir_in(parent)?;
    let staged = stage.path().join(name);
    let mut cargo = cargo();
    cargo
        .args(["new", "--bin", "--vcs", "none", "--name", name])
        .arg(&staged);
    ensure!(
        status(&mut cargo)? == ExitCode::SUCCESS,
        "Cargo could not create '{name}'"
    );
    let manifest = staged.join("Cargo.toml");
    let mut document = read(&manifest)?.parse::<DocumentMut>()?;
    document["package"]["rust-version"] = toml_edit::value("1.95");
    document["dependencies"]["glide-ui"] = dependency;
    if template == "mobile" {
        let mut types = toml_edit::Array::new();
        types.push("cdylib");
        types.push("rlib");
        document["lib"]["crate-type"] = toml_edit::value(types);
        let android = &mut document["target"]["cfg(target_os = \"android\")"]["dependencies"];
        android["android-activity"] =
            "{ version = \"=0.6.1\", features = [\"native-activity\"] }".parse()?;
        android["gpui-mobile"] =
            "{ package = \"gpui_ce_mobile\", version = \"=0.3.0\" }".parse()?;
    }
    fs::write(manifest, document.to_string())?;
    fs::write(staged.join("src/main.rs"), main)?;
    if template == "mobile" {
        fs::write(staged.join("src/lib.rs"), MOBILE_LIB)?;
    }
    fs::create_dir(staged.join("ui"))?;
    fs::write(staged.join("ui/main.gld"), ui)?;
    fs::write(staged.join(".gitignore"), "/target\n")?;
    fs::create_dir(&path)
        .with_context(|| format!("create {}; destination must not exist", path.display()))?;
    for entry in fs::read_dir(&staged)? {
        let entry = entry?;
        fs::rename(entry.path(), path.join(entry.file_name()))?;
    }
    println!("Created {template} project at {}", path.display());
    Ok(())
}

pub fn init(path: &Path, glide_path: Option<&Path>) -> Result<()> {
    let manifest = path.join("Cargo.toml");
    let original = read(&manifest)?;
    let mut document = original.parse::<DocumentMut>()?;
    ensure!(
        document.get("package").is_some(),
        "initialize a Cargo package, not a virtual workspace"
    );
    let dependencies = document
        .entry("dependencies")
        .or_insert_with(toml_edit::table);
    let dependencies = dependencies
        .as_table_like_mut()
        .context("dependencies is not a table")?;
    let changed = !dependencies.contains_key("glide-ui");
    if changed {
        dependencies.insert("glide-ui", dependency(glide_path)?);
        ensure!(
            fs::symlink_metadata(&manifest)?.is_file(),
            "Cargo.toml must be a regular file"
        );
    } else {
        ensure!(
            glide_path.is_none(),
            "glide-ui is already configured; edit Cargo.toml to change its source"
        );
    }
    let ui_dir = path.join("ui");
    match fs::symlink_metadata(&ui_dir) {
        Ok(metadata) => ensure!(
            metadata.is_dir(),
            "{} must be a real directory",
            ui_dir.display()
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => fs::create_dir(&ui_dir)?,
        Err(error) => return Err(error.into()),
    }
    let ui_path = ui_dir.join("main.gld");
    if let Ok(metadata) = fs::symlink_metadata(&ui_path) {
        ensure!(
            metadata.is_file(),
            "{} must be a regular file",
            ui_path.display()
        );
    }
    let staged_ui = stage_file(&ui_path, MINIMAL_UI, false)?;
    let staged_manifest = if changed {
        Some(stage_file(&manifest, &document.to_string(), true)?)
    } else {
        None
    };
    if let Some(staged) = staged_manifest {
        ensure!(
            read(&manifest)? == original,
            "Cargo.toml changed while initializing"
        );
        staged.persist(&manifest).map_err(|error| error.error)?;
    }
    match staged_ui.persist_noclobber(&ui_path) {
        Ok(_) => println!("Created {}", ui_path.display()),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            ensure!(
                fs::symlink_metadata(&ui_path)?.is_file(),
                "{} must be a regular file",
                ui_path.display()
            );
            println!("Kept {}", ui_path.display());
        }
        Err(error) => {
            return Err(error.error).with_context(|| format!("create {}", ui_path.display()));
        }
    }
    println!(
        "Kept existing Rust sources. Use glide_ui::app(\"My App\").load(\"ui/main.gld\").run() in your entry point."
    );
    Ok(())
}

fn dependency(path: Option<&Path>) -> Result<Item> {
    let version = env!("CARGO_PKG_VERSION");
    let Some(path) = path else {
        return Ok(toml_edit::value(version));
    };
    let path = path
        .canonicalize()
        .with_context(|| format!("find Glide source at {}", path.display()))?;
    let manifest = read(&path.join("Cargo.toml"))?.parse::<DocumentMut>()?;
    ensure!(
        manifest
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(Item::as_str)
            == Some("glide-ui"),
        "{} is not a glide-ui source checkout",
        path.display()
    );
    let mut dependency = InlineTable::new();
    dependency.insert(
        "path",
        Value::from(path.to_str().context("Glide path must be UTF-8")?),
    );
    dependency.insert("version", Value::from(version));
    Ok(toml_edit::value(dependency))
}

pub fn manifest(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return path
            .canonicalize()
            .with_context(|| format!("find manifest {}", path.display()));
    }
    env::current_dir()?
        .ancestors()
        .map(|path| path.join("Cargo.toml"))
        .find(|path| path.is_file())
        .context("no Cargo.toml found; specify --manifest-path")
}

pub fn gld(root: &Path, format: bool, check: bool) -> Result<()> {
    let main = root.join("ui/main.gld");
    if main.is_file() {
        glide_ui::gld::Document::load(&main)?;
    }
    let mut paths = Vec::new();
    for entry in ignore::WalkBuilder::new(root)
        .require_git(false)
        .filter_entry(|entry| entry.depth() == 0 || entry.file_name() != "target")
        .build()
    {
        let entry = entry?;
        if entry.file_type().is_some_and(|kind| kind.is_file())
            && entry.path().extension().is_some_and(|ext| ext == "gld")
        {
            paths.push(entry.into_path());
        }
    }
    paths.sort();
    let mut changes = Vec::new();
    for path in paths {
        if path != main {
            glide_ui::gld::check_file(&path)?;
        }
        if format {
            let source = read(&path)?;
            let formatted = glide_ui::gld::format_source(&path.to_string_lossy(), &source)?;
            if source != formatted {
                changes.push((path, source, formatted));
            }
        }
    }
    if check {
        for (path, _, _) in &changes {
            eprintln!("{} needs formatting", path.display());
        }
        ensure!(changes.is_empty(), "run glide fmt to format these files");
    }
    for (path, original, formatted) in changes {
        let staged = stage_file(&path, &formatted, true)?;
        ensure!(
            read(&path)? == original,
            "{} changed while formatting",
            path.display()
        );
        staged
            .persist(&path)
            .with_context(|| format!("format {}", path.display()))?;
    }
    Ok(())
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("read {}", path.display()))
}

fn stage_file(path: &Path, text: &str, preserve_permissions: bool) -> Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(path.parent().context("path needs a parent")?)?;
    if preserve_permissions {
        file.as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
    }
    file.write_all(text.as_bytes())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_validate_with_their_application_bindings() {
        use glide_ui::gld::{Document, Viewport};

        for source in [MINIMAL_UI, DESKTOP_UI, MOBILE_UI] {
            let mut view = glide_ui::app("Template")
                .document(Document::parse(source).unwrap())
                .state("count", 0)
                .state("name", "")
                .on("increment", |_| {})
                .into_view()
                .unwrap();
            for width in [360., 900.] {
                view.validate_at(Viewport::new(width, 600.)).unwrap();
            }
        }
    }

    #[test]
    fn init_preserves_existing_rust_ui_and_manifest_comments() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let manifest = "[package]\nname = \"test-app\" # keep this comment\nversion = \"0.1.0\"\n";
        fs::write(root.join("Cargo.toml"), manifest).unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        fs::create_dir(root.join("ui")).unwrap();
        fs::write(root.join("ui/main.gld"), "Text { text: \"My UI\" }").unwrap();

        init(root, None).unwrap();
        let edited = read(&root.join("Cargo.toml")).unwrap();
        assert!(edited.contains(manifest));
        assert!(edited.contains("glide-ui = \"1.0.0\""));
        init(root, None).unwrap();
        assert_eq!(read(&root.join("Cargo.toml")).unwrap(), edited);
        assert_eq!(read(&root.join("src/main.rs")).unwrap(), "fn main() {}");
        assert_eq!(
            read(&root.join("ui/main.gld")).unwrap(),
            "Text { text: \"My UI\" }"
        );
    }
}
