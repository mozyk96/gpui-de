"""Run Cargo against the pinned GPUI-CE WGPU renderer patch."""

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
PATCH = ROOT / "renderer/gpui-ce-wgpu-0.3.0.patch"
UPSTREAM = "58ff79777198b35e78467795eb50eb258d640eb9"


def main():
    if len(sys.argv) < 2:
        sys.exit("usage: python tools/cargo-scene-backdrop.py <cargo subcommand> [args...]")
    env = os.environ.copy()
    cargo = env.get("CARGO", "cargo")
    host = next(
        line.split(": ", 1)[1]
        for line in subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
        if line.startswith("host: ")
    )
    if not any(platform in host for platform in ("linux", "freebsd")):
        sys.exit("the renderer patch is for Linux and FreeBSD WGPU windows")

    metadata = json.loads(subprocess.check_output(
        [cargo, "metadata", "--locked", "--format-version", "1", "--filter-platform", host],
        cwd=ROOT,
    ))
    candidates = [
        Path(package["manifest_path"]).parent
        for package in metadata["packages"]
        if package["name"] == "gpui_ce_wgpu" and package["version"] == "0.3.0"
        and (package["source"] or "").startswith("registry+")
    ]
    if len(candidates) != 1:
        sys.exit("expected the registry gpui_ce_wgpu 0.3.0 dependency")
    source = candidates[0]
    provenance = json.loads((source / ".cargo_vcs_info.json").read_text())
    if provenance["git"]["sha1"] != UPSTREAM:
        sys.exit("the WGPU source does not match the upstream revision of the patch")

    digest = hashlib.sha256(PATCH.read_bytes()).hexdigest()[:16]
    output = Path(metadata["target_directory"]) / f"gpui-ce-wgpu-backdrop-{digest}"
    output.parent.mkdir(parents=True, exist_ok=True)
    if not output.exists():
        with tempfile.TemporaryDirectory(dir=output.parent) as temporary:
            staging = Path(temporary) / "source"
            shutil.copytree(source, staging)
            subprocess.run(["patch", "--batch", "-p1", "-i", str(PATCH)], check=True, cwd=staging)
            try:
                staging.rename(output)
            except OSError:
                if not output.is_dir():
                    raise
    if sys.argv[1:] == ["--print-renderer-path"]:
        print(output)
        return 0

    # Keep the registry dependency graph and lock of the ordinary package clean.
    env["CARGO_TARGET_DIR"] = str(Path(metadata["target_directory"]))
    env["GPUI_DE_SCENE_BACKDROP"] = "1"
    patch_table = (
        "\n[patch.crates-io]\n"
        f"gpui_ce_wgpu = {{ path = {json.dumps(str(output), ensure_ascii=False)} }}\n"
    )
    with tempfile.TemporaryDirectory(prefix="gpui-de-backdrop-build-", dir=output.parent) as directory:
        workspace = Path(directory)
        original = ROOT / "Cargo.toml"
        (workspace / "Cargo.toml").write_text(original.read_text() + patch_table)
        for name in ("src", "examples", "build.rs", "README.md", "LICENSE-APACHE", "NOTICE"):
            (workspace / name).symlink_to(ROOT / name)
        lock = (ROOT / "Cargo.lock").read_text()
        expected, replacements = re.subn(
            r'(\[\[package\]\]\nname = "gpui_ce_wgpu"\nversion = "0\.3\.0"\n)'
            r'source = "registry\+[^\n]+"\nchecksum = "[0-9a-f]+"\n',
            r"\1",
            lock,
        )
        if replacements != 1:
            sys.exit("the lockfile does not contain the pinned registry renderer")
        workspace_lock = workspace / "Cargo.lock"
        workspace_lock.write_text(lock)
        subprocess.run(
            [cargo, "metadata", "--offline",
             "--format-version", "1", "--filter-platform", host],
            env=env, cwd=workspace, stdout=subprocess.DEVNULL, check=True,
        )
        if workspace_lock.read_text() != expected:
            sys.exit("the renderer overlay unexpectedly changed other locked dependencies")
        return subprocess.call([cargo, *sys.argv[1:]], env=env, cwd=workspace)


if __name__ == "__main__":
    sys.exit(main())
