"""Install a PolyAct release or local package with the same checks on every platform."""

from __future__ import annotations

import argparse
import filecmp
import hashlib
import json
import os
import platform
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import uuid
import zipfile
from contextlib import contextmanager
from pathlib import Path

MANIFEST = "polyact-package.json"  # Required by the Rust install-context crate.
WINDOWS = os.name == "nt"
SUFFIX = ".exe" if WINDOWS else ""
ENTRY = f"bin/polyact{SUFFIX}"
EXEC_SERVER = f"bin/polyact-exec-server{SUFFIX}"
DIRECTORIES = {"bin", "polyact-path", "polyact-resources"}
MATERIALS = {"LICENSE", "NOTICE"}
if sys.platform == "linux":
    MATERIALS.add("bwrap-source.zip")


def host_targets() -> set[str]:
    machine = platform.machine().lower()
    arch = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    if arch not in ("x86_64", "aarch64"):
        raise ValueError(f"Unsupported processor: {machine}")
    if WINDOWS:
        return {f"{arch}-pc-windows-msvc"}
    if sys.platform == "darwin":
        return {f"{arch}-apple-darwin"}
    if sys.platform == "linux":
        return {f"{arch}-unknown-linux-{abi}" for abi in ("gnu", "musl")}
    raise ValueError(f"Unsupported operating system: {sys.platform}")


def runtime_files() -> set[str]:
    files = {
        ENTRY,
        EXEC_SERVER,
        f"bin/polyact-code-mode-host{SUFFIX}",
        f"polyact-path/rg{SUFFIX}",
    }
    if WINDOWS:
        files.update(
            {
                "polyact-resources/polyact-command-runner.exe",
                "polyact-resources/polyact-windows-sandbox-setup.exe",
            }
        )
    elif sys.platform == "linux":
        files.add("polyact-resources/bwrap")
    return files


def is_link(path: Path) -> bool:
    # Also reject Windows junctions on Python versions without Path.is_junction.
    info = path.lstat()
    return stat.S_ISLNK(info.st_mode) or bool(
        getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    )


def validate(root: Path) -> str:
    for name in DIRECTORIES:
        directory = root / name
        if not directory.is_dir() or is_link(directory):
            raise ValueError(f"Invalid package directory: {name}")
    for name in runtime_files() | {MANIFEST}:
        path = root / name
        if not path.is_file() or is_link(path) or path.stat().st_size == 0:
            raise ValueError(f"Missing or invalid package file: {name}")
    manifest = root / MANIFEST
    if manifest.stat().st_size > 65536:
        raise ValueError("Oversized package manifest")
    meta = json.loads(manifest.read_text(encoding="utf-8"))
    expected = {
        "variant": "polyact",
        "layoutVersion": 1,
        "entrypoint": ENTRY,
        "execServer": EXEC_SERVER,
        "resourcesDir": "polyact-resources",
        "pathDir": "polyact-path",
    }
    if not isinstance(meta, dict) or any(meta.get(k) != v for k, v in expected.items()):
        raise ValueError("Expected a PolyAct CLI package with layout version 1")
    targets = sorted(host_targets())
    if meta.get("target") not in targets:
        raise ValueError(f"Wrong platform, expected one of {targets}")
    version = meta.get("version")
    if not isinstance(version, str) or not re.fullmatch(
        r"[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?", version
    ):
        raise ValueError("Invalid PolyAct package version")
    return version


def copy_package(source: Path, stage: Path, sha256: str | None) -> None:
    # Only known regular files are written. Never use paths supplied by a manifest.
    allowed = runtime_files() | {MANIFEST} | MATERIALS
    for directory in DIRECTORIES:
        (stage / directory).mkdir()
    if source.is_dir():
        if sha256 is not None:
            raise ValueError("--sha256 requires a package archive")
        validate(source)
        for name in allowed:
            path = source / name
            if path.is_file() and not is_link(path):
                shutil.copyfile(path, stage / name)
    else:
        with source.open("rb") as stream:
            if sha256 is not None:
                digest = hashlib.sha256()
                for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(chunk)
                if sha256.lower() != digest.hexdigest():
                    raise ValueError("Package SHA-256 mismatch")
                stream.seek(0)
            if zipfile.is_zipfile(stream):
                stream.seek(0)
                with zipfile.ZipFile(stream) as archive:
                    for member in archive.infolist():
                        name = member.filename
                        if member.is_dir() and name.rstrip("/") in DIRECTORIES:
                            continue
                        kind = stat.S_IFMT(member.external_attr >> 16)
                        if name not in allowed or kind not in (0, stat.S_IFREG):
                            raise ValueError(f"Unexpected ZIP entry: {name!r}")
                        with (
                            archive.open(member) as src,
                            (stage / name).open("xb") as dst,
                        ):
                            shutil.copyfileobj(src, dst)
            else:
                stream.seek(0)
                with tarfile.open(fileobj=stream, mode="r:gz") as archive:
                    for member in archive:
                        name = member.name
                        if member.isdir() and name in DIRECTORIES:
                            continue
                        if name not in allowed or not member.isfile():
                            raise ValueError(f"Unexpected tar entry: {name!r}")
                        with (
                            archive.extractfile(member) as src,
                            (stage / name).open("xb") as dst,
                        ):
                            shutil.copyfileobj(src, dst)
    if not WINDOWS:
        for name in runtime_files():
            (stage / name).chmod(0o755)


# Both names read one atomic selection. No Python is needed to run PolyAct.
POSIX_LAUNCHER = b"""#!/bin/sh
set -eu
root=$(CDPATH= cd -P "$(dirname "$0")/.." && pwd)
IFS= read -r release < "$root/current"
exec "$root/releases/$release/bin/polyact" "$@"
"""
WINDOWS_LAUNCHER = (
    b"@echo off\r\n"
    b"setlocal DisableDelayedExpansion\r\n"
    b'set "release="\r\n'
    b'set /p "release=" < "%~dp0..\\current" || exit /b 1\r\n'
    b'"%~dp0..\\releases\\%release%\\bin\\polyact.exe" %*\r\n'
    b"exit /b %errorlevel%\r\n"
)


@contextmanager
def install_lock(prefix: Path):
    lock = prefix / ".polyact-install.lock"
    if lock.is_symlink() or (lock.exists() and (is_link(lock) or not lock.is_file())):
        raise ValueError(f"Installation locked: {lock}")
    # Never unlink a lock file. A second process could otherwise acquire a
    # different inode while a first process still holds the original lock.
    flags = os.O_RDWR | os.O_CREAT | getattr(os, "O_NOFOLLOW", 0)
    with os.fdopen(os.open(lock, flags, 0o600), "r+b") as handle:
        info = os.fstat(handle.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
            raise ValueError(f"Invalid installation lock: {lock}")
        try:
            if WINDOWS:
                import msvcrt

                msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl

                fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as exc:
            raise ValueError(f"Installation locked: {lock}") from exc
        # Closing the handle (including process death) releases the OS lock.
        yield


def ensure_executable(path: Path) -> None:
    info = path.lstat()
    if info.st_mode & stat.S_IXUSR:
        return
    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
        raise ValueError(f"Refusing to change permissions on a linked file: {path}")
    path.chmod((info.st_mode & 0o777) | stat.S_IXUSR)


def read_selection(path: Path) -> list[str]:
    if not path.exists() and not path.is_symlink():
        return []
    if is_link(path) or not path.is_file():
        raise ValueError(f"Refusing to replace {path}")
    entries = path.read_text(encoding="ascii").splitlines()
    if not 1 <= len(entries) <= 2 or any(
        not re.fullmatch(r"[0-9a-f]{32}", entry) for entry in entries
    ):
        raise ValueError(f"Invalid PolyAct release selection: {path}")
    return entries


def same_package(stage: Path, installed: Path) -> bool:
    if not installed.is_dir() or is_link(installed):
        return False
    for name in DIRECTORIES:
        path = installed / name
        if not path.is_dir() or is_link(path):
            return False
    for name in {MANIFEST} | MATERIALS | runtime_files():
        old, new = installed / name, stage / name
        if not new.exists() and not old.exists():
            continue
        if not old.is_file() or is_link(old) or not new.is_file():
            return False
        if not filecmp.cmp(old, new, shallow=False):
            return False
    return True


def install(prefix: Path, source: Path | None, sha256: str | None) -> str:
    prefix.mkdir(parents=True, exist_ok=True)
    if is_link(prefix):
        raise ValueError("Choose a real installation directory")
    releases = prefix / "releases"
    commands = prefix / "bin"
    selection = prefix / "current"
    with install_lock(prefix):
        previous = read_selection(selection)
        for directory in (releases, commands):
            directory.mkdir(exist_ok=True)
            if is_link(directory):
                raise ValueError(f"Refusing to install through a link: {directory}")
        launcher = WINDOWS_LAUNCHER if WINDOWS else POSIX_LAUNCHER
        missing = []
        existing = []
        for command in ("polyact", "pa"):
            if WINDOWS:
                for suffix in (".exe", ".com", ".bat", ".ps1"):
                    conflict = commands / (command + suffix)
                    if conflict.exists():
                        raise ValueError(f"Conflicting command: {conflict}")
            path = commands / (command + ".cmd" if WINDOWS else command)
            if path.is_symlink() or path.exists():
                if is_link(path) or not path.is_file() or path.read_bytes() != launcher:
                    raise ValueError(
                        f"Refusing to overwrite an unrelated command: {path}"
                    )
                existing.append(path)
            else:
                missing.append(path)

        with tempfile.TemporaryDirectory(dir=prefix, prefix=".stage-") as tmp:
            stage = Path(tmp) / "package"
            if source is None:
                if len(previous) != 2:
                    raise ValueError("No previous PolyAct release to restore")
                release = previous[1]
                root = releases / release
                if is_link(root):
                    raise ValueError("Invalid rollback directory")
                version = validate(root)
            else:
                stage.mkdir()
                copy_package(source, stage, sha256)
                version = validate(stage)
                release = next(
                    (item for item in previous if same_package(stage, releases / item)),
                    uuid.uuid4().hex,
                )

            candidate = Path(tmp) / "current"
            selected = (
                previous if previous[:1] == [release] else [release, *previous[:1]]
            )
            # cmd.exe's redirected SET /P can read across a bare LF when a
            # rollback ID follows. POSIX read would retain a trailing CR.
            newline = "\r\n" if WINDOWS else "\n"
            candidate.write_bytes((newline.join(selected) + newline).encode("ascii"))
            created = []
            moved = False
            try:
                if not WINDOWS:
                    for path in existing:
                        ensure_executable(path)
                    if release in previous:
                        for name in runtime_files():
                            ensure_executable(releases / release / name)
                for path in missing:
                    with path.open("xb") as out:
                        created.append(path)
                        out.write(launcher)
                    if not WINDOWS:
                        path.chmod(0o755)
                if release not in previous:
                    stage.rename(releases / release)
                    moved = True
                os.replace(candidate, selection)
            except BaseException:
                if moved:
                    (releases / release).rename(stage)
                for path in created:
                    path.unlink()
                raise
    return version


def default_prefix() -> Path:
    if WINDOWS:
        local = Path(os.environ.get("LOCALAPPDATA") or Path.home() / "AppData/Local")
        return local / "Programs/PolyAct"
    return Path.home() / ".local/share/polyact"


RELEASE = "0.177.5"
DIGESTS = {
    "x86_64-pc-windows-msvc": "7d9a8dbee5aaf2edb6214d829a6c31b805508d128c245b074182e17d57a50c8e",
    "x86_64-unknown-linux-gnu": "ec5e843539521cdd32b08ab45b227d2a33ce7e6c8a8bc4c76c2e80c5a03241c0",
}


def install_release(prefix: Path) -> str:
    targets = host_targets().intersection(DIGESTS)
    if not targets:
        raise ValueError("This release supports Windows x64 and Linux x64 (glibc)")
    target = targets.pop()
    filename = f"polyact-{RELEASE}-{target}-pi.tgz"
    with tempfile.TemporaryDirectory(prefix="polyact-download-") as tmp:
        archive = Path(tmp) / filename
        subprocess.run(
            ["gh", "release", "download", f"v{RELEASE}", "--repo",
             "github.com/ringlochid/polyact-cli", "--pattern", filename,
             "--dir", tmp],
            check=True,
        )
        native = Path(tmp) / "native"
        native.mkdir()
        with archive.open("rb") as stream:
            digest = hashlib.sha256()
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(chunk)
            if digest.hexdigest() != DIGESTS[target]:
                raise ValueError("Release SHA-256 mismatch")
            stream.seek(0)
            # Keep the native runtime only. Never extract arbitrary archive paths.
            remaining = {f"package/vendor/{target}/{name}": name
                         for name in runtime_files() | MATERIALS | {MANIFEST}}
            with tarfile.open(fileobj=stream, mode="r|gz") as package:
                for member in package:
                    name = remaining.pop(member.name, None)
                    if name is None:
                        continue
                    if not member.isfile():
                        raise ValueError(f"Invalid native file: {name}")
                    path = native / name
                    path.parent.mkdir(parents=True, exist_ok=True)
                    with package.extractfile(member) as src, path.open("xb") as dst:
                        shutil.copyfileobj(src, dst)
                    if not remaining:
                        break
        if remaining or validate(native) != RELEASE:
            raise ValueError("Incomplete or mismatched PolyAct release")
        return install(prefix, native, None)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "package", nargs="?", type=Path, help="PolyAct directory, ZIP or tar.gz"
    )
    parser.add_argument(
        "--prefix",
        type=Path,
        default=default_prefix(),
        help="dedicated install directory",
    )
    parser.add_argument("--sha256", help="expected SHA-256 of the local archive")
    parser.add_argument(
        "--rollback",
        action="store_true",
        help="switch to the previous installed release",
    )
    parser.add_argument("--release", action="store_true",
                        help=f"download the native CLI from v{RELEASE} with GitHub CLI")
    args = parser.parse_args()
    if sum((args.release, args.rollback, args.package is not None)) != 1:
        parser.error("provide a local package, --release or --rollback")
    if args.sha256 is not None and args.package is None:
        parser.error("--sha256 requires a local package")
    prefix = args.prefix.expanduser().absolute()
    try:
        if args.release:
            version = install_release(prefix)
        else:
            version = install(prefix, args.package, args.sha256)
    except (
        ValueError,
        subprocess.CalledProcessError,
        OSError,
        tarfile.TarError,
        zipfile.BadZipFile,
        RuntimeError,
    ) as exc:
        print(f"PolyAct installation failed: {exc}", file=sys.stderr)
        return 1
    print(f"PolyAct {version} active. Commands: polyact, pa")
    print(f"Add this directory to PATH: {prefix / 'bin'}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
