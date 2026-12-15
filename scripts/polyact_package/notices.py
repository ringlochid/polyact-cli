"""Assemble redistribution materials alongside the actual package payload."""

import hashlib
import json
import shutil
import zipfile
from collections import defaultdict
from pathlib import Path

from .targets import REPO_ROOT

RUST_ROOT = REPO_ROOT / "polyact-rs"
LICENSES = Path(__file__).with_name("licenses")
BWRAP_SOURCE = "bwrap-source.zip"


def bwrap_digest(binary: Path) -> str:
    return hashlib.sha256(binary.read_bytes()).hexdigest()


def write_bwrap_source(output: Path) -> None:
    """A small standalone workspace, with no dependency on a public Git checkout."""
    import tomllib

    manifest = tomllib.loads((RUST_ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    workspace = manifest["workspace"]
    files = [
        "bwrap/Cargo.toml",
        "bwrap/src/main.rs",
        "bwrap/build.rs",
        "bwrap/config.h",
        "vendor/bubblewrap/COPYING",
        "vendor/bubblewrap/README.md",
        "vendor/bubblewrap/bubblewrap.c",
    ]
    for module in ("network", "bind-mount", "utils"):
        files.extend(f"vendor/bubblewrap/{module}.{ext}" for ext in ("c", "h"))

    with zipfile.ZipFile(output, "x") as archive:

        def add(name: str, contents: bytes) -> None:
            archive.writestr(zipfile.ZipInfo(name), contents, zipfile.ZIP_DEFLATED)

        for name in files:
            add(name, (RUST_ROOT / name).read_bytes())
        for name in ("LICENSE", "NOTICE"):
            add(name, (REPO_ROOT / name).read_bytes())
        add("Cargo.lock", (RUST_ROOT / "Cargo.lock").read_bytes())
        add(
            "Cargo.toml",
            f"""# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
[workspace]
members = ["bwrap"]
resolver = "{workspace["resolver"]}"

[workspace.package]
version = "{workspace["package"]["version"]}"
edition = "{workspace["package"]["edition"]}"
license = "{workspace["package"]["license"]}"

[workspace.dependencies]
libc = "{workspace["dependencies"]["libc"]}"

[workspace.lints.rust]
""".encode(),
        )
        add(
            "BUILD.txt",
            b"""PolyAct bwrap source and relinking instructions

On Linux install Rust with Cargo (edition 2024), a C compiler, pkg-config
and libcap development headers. Extract this archive into an empty directory.
You may edit vendor/bubblewrap or bwrap before rebuilding. Run

    cargo build --release --bin bwrap
    ./target/release/bwrap --version

Cargo uses the included PolyAct lockfile as a starting point and prunes
unrelated workspace packages. It needs crates.io access or a local cache.
The Rust wrapper links the C sources using bwrap/build.rs. The resulting
executable is standalone. To bundle a modified executable with PolyAct,
rebuild PolyAct using scripts/build_polyact_package.py --bwrap-bin PATH
so the new binary's SHA-256 is embedded in the application.
""",
        )


def artifact_manifests(lines) -> set[Path]:
    return {
        Path(message["manifest_path"])
        for line in lines
        if (message := json.loads(line)).get("reason") == "compiler-artifact"
        and not message["package_id"].startswith("path+")
    }


def license_files(manifest: Path, package: dict):
    # Some Git dependencies keep shared notices at the repository root.
    root = manifest.parent
    folders = [root]
    if not (root / ".cargo-ok").exists():
        for parent in (root, *root.parents):
            if (parent / ".git").exists():
                if parent != root:
                    folders.append(parent)
                break
    declared = package.get("license-file")
    if isinstance(declared, str):
        path = (root / declared).resolve()
        if path.is_relative_to(folders[-1].resolve()) and path.is_file():
            yield path
    for folder in folders:
        for directory in (folder, folder / "licenses"):
            if not directory.is_dir() or directory.is_symlink():
                continue
            for file in directory.iterdir():
                if directory == folder and not file.name.upper().startswith(
                    ("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT")
                ):
                    continue
                if file.is_file() and not file.is_symlink():
                    yield file


def crate_notices(manifests: set[Path]) -> str:
    """Include the actual Cargo build's license texts once per unique text."""
    import tomllib

    index = []
    texts = defaultdict(set)
    missing = []
    for manifest in sorted(manifests):
        package = tomllib.loads(manifest.read_text(encoding="utf-8"))["package"]
        name = package["name"]
        version = package.get("version")
        label = f"{name} {version}" if isinstance(version, str) else name
        license_id = package.get("license")
        index.append(
            f"{label} ({license_id if isinstance(license_id, str) else 'see source'})"
        )
        found = False
        for file in license_files(manifest, package):
            data = file.read_bytes()
            if b"\x00" in data:
                continue
            content = data.decode("utf-8", errors="replace").strip()
            if content:
                texts[content].add(label)
                found = True
        if not found:
            missing.append(label)

    if missing:
        print(
            "Review crates without packaged license files:", ", ".join(sorted(missing))
        )
    return "\n\n".join(
        [
            "Rust build dependencies (including build tools)\n"
            + "\n".join(sorted(index)),
            *(
                ", ".join(sorted(names)) + "\n" + text
                for text, names in sorted(texts.items())
            ),
        ]
    )


def write_notices(root: Path, linux: bool, manifests: set[Path]) -> None:
    shutil.copyfile(REPO_ROOT / "LICENSE", root / "LICENSE")
    notices = [(REPO_ROOT / "NOTICE").read_text(encoding="utf-8")]
    if linux:
        write_bwrap_source(root / BWRAP_SOURCE)
        notices.append(
            "The Linux helper bwrap links bubblewrap, copyright (C) 2016 Alexander "
            "Larsson, under LGPL-2.0-or-later. See bwrap-source.zip for the "
            "corresponding source, wrapper and relinking instructions. You may "
            "modify this helper for your own use and reverse engineer it to debug "
            "those modifications.\n\n"
            + (RUST_ROOT / "vendor/bubblewrap/COPYING").read_text(encoding="utf-8")
        )
    notices.append(
        "WezTerm\n"
        + (REPO_ROOT / "third_party/wezterm/LICENSE").read_text(encoding="utf-8")
    )
    notices.append(
        "Abseil is used under Apache-2.0 (see LICENSE). The PolyAct V8 build "
        "uses a patched Abseil with a private inline namespace."
    )
    for file in sorted(LICENSES.glob("*.txt")):
        notices.append(file.stem + "\n" + file.read_text(encoding="utf-8"))
    if manifests:
        notices.append(crate_notices(manifests))
    (root / "NOTICE").write_text(
        "\n\n".join(notices) + "\n", encoding="utf-8", newline="\n"
    )
