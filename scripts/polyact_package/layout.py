# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
"""Canonical PolyAct package directory layout."""

import json
import os
import shutil
import stat
import tempfile
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path

from .notices import BWRAP_SOURCE, write_notices
from .output import checked_output_path
from .targets import PACKAGE_VARIANTS, PackageInputs, PackageVariant, TargetSpec

LAYOUT_VERSION = 1


def validate_package_output(package_dir: Path, *, force: bool) -> Path:
    package_dir = checked_output_path(package_dir)
    if package_dir.exists():
        if not package_dir.is_dir():
            raise RuntimeError(
                f"Package output exists and is not a directory: {package_dir}"
            )
        if any(package_dir.iterdir()):
            if not force:
                raise RuntimeError(
                    f"Package output directory is not empty: {package_dir}. "
                    "Pass --force to replace it."
                )
            manifest = checked_output_path(package_dir / "polyact-package.json")
            try:
                metadata = (
                    json.loads(manifest.read_text(encoding="utf-8"))
                    if manifest.is_file() and manifest.stat().st_size <= 65536
                    else None
                )
            except (OSError, ValueError):
                metadata = None
            if (
                not isinstance(metadata, dict)
                or metadata.get("layoutVersion") != LAYOUT_VERSION
                or not isinstance(metadata.get("variant"), str)
                or metadata["variant"] not in PACKAGE_VARIANTS
            ):
                raise RuntimeError(
                    f"Refusing to replace a non-package directory: {package_dir}"
                )
    return package_dir


@contextmanager
def staged_package_dir(package_dir: Path, *, force: bool) -> Iterator[Path]:
    package_dir = validate_package_output(package_dir, force=force)
    package_dir.parent.mkdir(parents=True, exist_ok=True)
    temp = Path(tempfile.mkdtemp(prefix=".polyact-package-", dir=package_dir.parent))
    stage = temp / "package"
    previous = temp / "previous"
    try:
        stage.mkdir()
        yield stage
        validate_package_output(package_dir, force=force)
        if package_dir.exists():
            package_dir.rename(previous)
        try:
            stage.rename(package_dir)
        except BaseException:
            if previous.exists():
                previous.rename(package_dir)
            raise
        if previous.exists():
            shutil.rmtree(previous)
    finally:
        # Preserve the previous directory if even restoring it failed.
        if not previous.exists():
            shutil.rmtree(temp)


def build_package_dir(
    package_dir: Path,
    version: str,
    variant: PackageVariant,
    spec: TargetSpec,
    inputs: PackageInputs,
    *,
    manifests: set[Path] | None = None,
) -> None:
    bin_dir = package_dir / "bin"
    resources_dir = package_dir / "polyact-resources"
    path_dir = package_dir / "polyact-path"
    bin_dir.mkdir()
    resources_dir.mkdir()
    path_dir.mkdir()

    entrypoint_name = variant.entrypoint_name(spec)
    copy_executable(
        inputs.entrypoint_bin,
        bin_dir / entrypoint_name,
        is_windows=spec.is_windows,
    )
    copy_executable(
        inputs.code_mode_host_bin,
        bin_dir / f"polyact-code-mode-host{spec.exe_suffix}",
        is_windows=spec.is_windows,
    )
    copy_executable(
        inputs.exec_server_bin,
        bin_dir / f"polyact-exec-server{spec.exe_suffix}",
        is_windows=spec.is_windows,
    )
    copy_executable(inputs.rg_bin, path_dir / spec.rg_name, is_windows=spec.is_windows)

    if inputs.bwrap_bin is not None:
        copy_executable(inputs.bwrap_bin, resources_dir / "bwrap", is_windows=False)

    if inputs.polyact_command_runner_bin is not None:
        copy_executable(
            inputs.polyact_command_runner_bin,
            resources_dir / "polyact-command-runner.exe",
            is_windows=True,
        )

    if inputs.polyact_windows_sandbox_setup_bin is not None:
        copy_executable(
            inputs.polyact_windows_sandbox_setup_bin,
            resources_dir / "polyact-windows-sandbox-setup.exe",
            is_windows=True,
        )

    write_notices(package_dir, spec.is_linux, manifests or set())
    metadata = {
        "layoutVersion": LAYOUT_VERSION,
        "version": version,
        "target": spec.target,
        "variant": variant.name,
        "entrypoint": f"bin/{entrypoint_name}",
        "execServer": f"bin/polyact-exec-server{spec.exe_suffix}",
        "resourcesDir": "polyact-resources",
        "pathDir": "polyact-path",
    }
    write_json(package_dir / "polyact-package.json", metadata)


def validate_package_dir(
    package_dir: Path,
    variant: PackageVariant,
    spec: TargetSpec,
) -> None:
    required_dirs = [
        Path("bin"),
        Path("polyact-resources"),
        Path("polyact-path"),
    ]
    for relative_dir in required_dirs:
        path = package_dir / relative_dir
        if not path.is_dir():
            raise RuntimeError(f"Missing package directory: {relative_dir}")

    metadata_path = package_dir / "polyact-package.json"
    if not metadata_path.is_file():
        raise RuntimeError("Missing package metadata: polyact-package.json")

    with open(metadata_path, encoding="utf-8") as fh:
        metadata = json.load(fh)

    expected_metadata = {
        "layoutVersion": LAYOUT_VERSION,
        "target": spec.target,
        "variant": variant.name,
        "entrypoint": f"bin/{variant.entrypoint_name(spec)}",
        "execServer": f"bin/polyact-exec-server{spec.exe_suffix}",
        "resourcesDir": "polyact-resources",
        "pathDir": "polyact-path",
    }
    for key, expected in expected_metadata.items():
        actual = metadata.get(key)
        if actual != expected:
            raise RuntimeError(
                f"Invalid package metadata field {key!r}: expected {expected!r}, got {actual!r}"
            )

    required_files = [
        Path("bin") / variant.entrypoint_name(spec),
        Path("bin") / f"polyact-code-mode-host{spec.exe_suffix}",
        Path("bin") / f"polyact-exec-server{spec.exe_suffix}",
        Path("polyact-path") / spec.rg_name,
    ]
    executable_files = list(required_files)
    required_files.extend([Path("LICENSE"), Path("NOTICE")])

    if spec.is_linux:
        required_files.append(Path(BWRAP_SOURCE))
        required_files.append(Path("polyact-resources") / "bwrap")
        executable_files.append(Path("polyact-resources") / "bwrap")

    if spec.is_windows:
        required_files.extend(
            [
                Path("polyact-resources") / "polyact-command-runner.exe",
                Path("polyact-resources") / "polyact-windows-sandbox-setup.exe",
            ]
        )

    for relative_file in required_files:
        path = package_dir / relative_file
        if not path.is_file():
            raise RuntimeError(f"Missing package file: {relative_file}")

    # Windows synthesizes mode bits from a file's extension. Unix archive
    # permissions are assigned when serializing a package on Windows.
    if os.name != "nt" and not spec.is_windows:
        for relative_file in executable_files:
            path = package_dir / relative_file
            if not is_executable(path):
                raise RuntimeError(f"Package file is not executable: {relative_file}")


def copy_executable(src: Path, dest: Path, *, is_windows: bool) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dest)
    if not is_windows:
        mode = dest.stat().st_mode
        dest.chmod(mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def write_json(path: Path, value: object) -> None:
    with open(path, "w", encoding="utf-8") as out:
        json.dump(value, out, indent=2)
        out.write("\n")


def is_executable(path: Path) -> bool:
    return bool(path.stat().st_mode & stat.S_IXUSR)
