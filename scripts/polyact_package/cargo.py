# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
"""Cargo builds for source-built PolyAct package artifacts."""

import os
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

from .notices import artifact_manifests, bwrap_digest
from .targets import REPO_ROOT, PackageVariant, TargetSpec
from .v8 import resolve_polyact_v8_cargo_env

POLYACT_RS_ROOT = REPO_ROOT / "polyact-rs"


@dataclass(frozen=True)
class SourceBuildOutputs:
    entrypoint_bin: Path
    code_mode_host_bin: Path
    exec_server_bin: Path
    bwrap_bin: Path | None
    polyact_command_runner_bin: Path | None
    polyact_windows_sandbox_setup_bin: Path | None
    manifests: set[Path]
    bwrap_sha256: str | None


def build_source_binaries(
    spec: TargetSpec,
    variant: PackageVariant,
    *,
    cargo: str,
    profile: str,
    entrypoint_bin: Path | None,
    code_mode_host_bin: Path | None,
    exec_server_bin: Path | None,
    bwrap_bin: Path | None,
    polyact_command_runner_bin: Path | None,
    polyact_windows_sandbox_setup_bin: Path | None,
) -> SourceBuildOutputs:
    validate_prebuilt_resource_inputs(
        spec,
        bwrap_bin=bwrap_bin,
        polyact_command_runner_bin=polyact_command_runner_bin,
        polyact_windows_sandbox_setup_bin=polyact_windows_sandbox_setup_bin,
    )
    binaries = source_binaries_for_target(
        spec,
        variant,
        build_entrypoint=entrypoint_bin is None,
        build_code_mode_host=code_mode_host_bin is None,
        build_exec_server=exec_server_bin is None,
        build_bwrap=spec.is_linux and bwrap_bin is None,
        build_polyact_command_runner=spec.is_windows
        and polyact_command_runner_bin is None,
        build_polyact_windows_sandbox_setup=spec.is_windows
        and polyact_windows_sandbox_setup_bin is None,
    )
    output_dir = cargo_profile_output_dir(spec, profile)
    manifests = set()

    def build(names: list[str], env: dict[str, str]) -> None:
        cmd = [
            cargo,
            "build",
            "--locked",
            "--target",
            spec.target,
            "--profile",
            profile,
        ]
        for binary in names:
            cmd.extend(["--bin", binary])

        print("+", " ".join(cmd))
        if profile == "release":
            with tempfile.TemporaryFile() as stream:
                subprocess.run(
                    [*cmd, "--message-format=json-render-diagnostics"],
                    cwd=POLYACT_RS_ROOT,
                    check=True,
                    env=env,
                    stdout=stream,
                )
                stream.seek(0)
                manifests.update(artifact_manifests(stream))
        else:
            subprocess.run(cmd, cwd=POLYACT_RS_ROOT, check=True, env=env)

    cargo_env = dict(os.environ)
    digest = None
    if spec.is_linux:
        if bwrap_bin is None:
            if "POLYACT_SKIP_BWRAP_BUILD" in cargo_env:
                raise RuntimeError("Cannot package a disabled bwrap build")
            if "POLYACT_BWRAP_SOURCE_DIR" in cargo_env:
                raise RuntimeError("Package builds require the vendored bwrap sources")
            binaries.remove("bwrap")
            build(["bwrap"], cargo_env.copy())
            bwrap_bin = output_dir / "bwrap"
        digest = bwrap_digest(bwrap_bin)
        cargo_env["POLYACT_BWRAP_SHA256"] = digest
        print("Bundled bwrap SHA-256:", digest)

    if binaries:
        if (
            entrypoint_bin is None
            or code_mode_host_bin is None
            or exec_server_bin is None
        ):
            cargo_env.update(resolve_polyact_v8_cargo_env(spec))
        build(binaries, cargo_env)

    outputs = SourceBuildOutputs(
        manifests=manifests,
        bwrap_sha256=digest,
        entrypoint_bin=resolve_output_path(
            entrypoint_bin,
            output_dir / variant.entrypoint_name(spec),
        ),
        code_mode_host_bin=(
            code_mode_host_bin.resolve()
            if code_mode_host_bin is not None
            else output_dir / f"polyact-code-mode-host{spec.exe_suffix}"
        ),
        exec_server_bin=(
            exec_server_bin.resolve()
            if exec_server_bin is not None
            else output_dir / f"polyact-exec-server{spec.exe_suffix}"
        ),
        bwrap_bin=resolve_output_path(
            bwrap_bin,
            output_dir / "bwrap" if spec.is_linux else None,
        ),
        polyact_command_runner_bin=resolve_output_path(
            polyact_command_runner_bin,
            output_dir / "polyact-command-runner.exe" if spec.is_windows else None,
        ),
        polyact_windows_sandbox_setup_bin=resolve_output_path(
            polyact_windows_sandbox_setup_bin,
            output_dir / "polyact-windows-sandbox-setup.exe"
            if spec.is_windows
            else None,
        ),
    )
    validate_source_outputs(outputs)
    return outputs


def source_binaries_for_target(
    spec: TargetSpec,
    variant: PackageVariant,
    *,
    build_entrypoint: bool,
    build_code_mode_host: bool,
    build_exec_server: bool,
    build_bwrap: bool,
    build_polyact_command_runner: bool,
    build_polyact_windows_sandbox_setup: bool,
) -> list[str]:
    binaries = []
    if build_entrypoint:
        binaries.append(variant.cargo_bin)
    if build_code_mode_host:
        binaries.append("polyact-code-mode-host")
    if build_exec_server:
        binaries.append("polyact-exec-server")
    if build_bwrap:
        binaries.append("bwrap")
    if build_polyact_command_runner:
        binaries.append("polyact-command-runner")
    if build_polyact_windows_sandbox_setup:
        binaries.append("polyact-windows-sandbox-setup")
    return binaries


def validate_prebuilt_resource_inputs(
    spec: TargetSpec,
    *,
    bwrap_bin: Path | None,
    polyact_command_runner_bin: Path | None,
    polyact_windows_sandbox_setup_bin: Path | None,
) -> None:
    if bwrap_bin is not None and not spec.is_linux:
        raise RuntimeError("--bwrap-bin is only supported for Linux targets.")
    if polyact_command_runner_bin is not None and not spec.is_windows:
        raise RuntimeError(
            "--polyact-command-runner-bin is only supported for Windows targets."
        )
    if polyact_windows_sandbox_setup_bin is not None and not spec.is_windows:
        raise RuntimeError(
            "--polyact-windows-sandbox-setup-bin is only supported for Windows targets."
        )


def resolve_output_path(
    explicit_path: Path | None, default_path: Path | None
) -> Path | None:
    if explicit_path is not None:
        return explicit_path.resolve()

    return default_path


def cargo_profile_output_dir(spec: TargetSpec, profile: str) -> Path:
    target_dir = cargo_target_dir()
    return target_dir / spec.target / cargo_profile_dirname(profile)


def cargo_target_dir() -> Path:
    target_dir = os.environ.get("CARGO_TARGET_DIR")
    if target_dir is None:
        return POLYACT_RS_ROOT / "target"

    path = Path(target_dir)
    if path.is_absolute():
        return path

    return POLYACT_RS_ROOT / path


def cargo_profile_dirname(profile: str) -> str:
    if profile == "dev":
        return "debug"
    if profile == "release":
        return "release"
    return profile


def validate_source_outputs(outputs: SourceBuildOutputs) -> None:
    for path in [
        outputs.entrypoint_bin,
        outputs.code_mode_host_bin,
        outputs.exec_server_bin,
        outputs.bwrap_bin,
        outputs.polyact_command_runner_bin,
        outputs.polyact_windows_sandbox_setup_bin,
    ]:
        if path is not None and not path.is_file():
            raise RuntimeError(f"cargo build did not produce expected binary: {path}")
