# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
"""Command-line interface for building PolyAct package directories."""

import argparse
import re
import tempfile
from pathlib import Path

from .archive import validate_archive_output, write_archive
from .cargo import build_source_binaries
from .layout import (
    build_package_dir,
    staged_package_dir,
    validate_package_dir,
    validate_package_output,
)
from .notices import artifact_manifests, bwrap_digest
from .output import protect_inputs
from .ripgrep import resolve_rg_bin
from .symbols import strip_binary
from .targets import (
    PACKAGE_VARIANTS,
    REPO_ROOT,
    TARGET_SPECS,
    PackageInputs,
    default_target,
    resolve_input_path,
)
from .version import read_workspace_version

# Release pipelines run this builder with system Python, so avoid new dependencies.
SEMVER_PATTERN = re.compile(
    r"(?P<major>0|[1-9][0-9]*)\."
    r"(?P<minor>0|[1-9][0-9]*)\."
    r"(?P<patch>0|[1-9][0-9]*)"
    r"(?:-(?P<prerelease>[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?"
    r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?"
)


def parse_package_version(value: str) -> str:
    match = SEMVER_PATTERN.fullmatch(value)
    if match is not None:
        components = (match.group(name) for name in ("major", "minor", "patch"))
        prerelease = match.group("prerelease") or ""
        if all(int(component) <= 2**64 - 1 for component in components) and all(
            not (part.isdigit() and len(part) > 1 and part.startswith("0"))
            for part in prerelease.split(".")
        ):
            return value

    raise argparse.ArgumentTypeError(f"invalid semantic version: {value!r}")


def parse_args() -> argparse.Namespace:
    return create_parser().parse_args()


def create_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Build a PolyAct package directory and optional archive.",
        formatter_class=argparse.ArgumentDefaultsHelpFormatter,
    )
    parser.add_argument(
        "--target",
        default=argparse.SUPPRESS,
        choices=sorted(TARGET_SPECS),
        help=(
            "Rust target triple for the package. Defaults to the release target "
            "for this host platform."
        ),
    )
    parser.add_argument(
        "--variant",
        choices=sorted(PACKAGE_VARIANTS),
        default="polyact",
        help="Package variant to build.",
    )
    parser.add_argument(
        "--package-version",
        type=parse_package_version,
        default=read_workspace_version(),
        help="Semantic version to record in polyact-package.json.",
    )
    parser.add_argument(
        "--package-dir",
        type=Path,
        default=argparse.SUPPRESS,
        help=(
            "Output directory to create as the package root. Defaults to a new temporary directory."
        ),
    )
    parser.add_argument(
        "--archive-output",
        type=Path,
        action="append",
        default=[],
        help=(
            "Optional archive output path. May be repeated. Supported suffixes: "
            ".tar.gz, .tgz, .tar.zst, .zip."
        ),
    )
    parser.add_argument(
        "--force",
        action="store_true",
        help="Replace an existing package directory or archive output.",
    )
    parser.add_argument(
        "--cargo-messages",
        type=Path,
        action="append",
        default=[],
        help="Cargo JSON output for prebuilt inputs, used for release license notices.",
    )
    parser.add_argument(
        "--cargo",
        default="cargo",
        help="Cargo executable to use for source-built package artifacts.",
    )
    parser.add_argument(
        "--cargo-profile",
        default="dev-small",
        help=(
            "Cargo profile for source-built package artifacts. Use release for release packages."
        ),
    )
    parser.add_argument(
        "--strip",
        choices=("auto", "all", "none"),
        default="auto",
        help=(
            "Strip Unix first-party package binaries: auto strips source-built "
            "release-profile inputs, all also strips other profiles and prebuilt "
            "inputs, none preserves symbols. "
            "Original inputs and third-party resources are never modified."
        ),
    )
    parser.add_argument(
        "--strip-tool",
        help="Target-compatible strip executable override, for example llvm-strip.",
    )
    parser.add_argument(
        "--entrypoint-bin",
        type=Path,
        help=(
            "Optional prebuilt entrypoint executable for the selected package "
            "variant. If omitted, the entrypoint is built with Cargo."
        ),
    )
    parser.add_argument(
        "--code-mode-host-bin",
        type=Path,
        help=(
            "Optional prebuilt polyact-code-mode-host executable. If omitted, "
            "the host is built with Cargo."
        ),
    )
    parser.add_argument(
        "--exec-server-bin",
        type=Path,
        help="Optional prebuilt polyact-exec-server executable. If omitted, build it with Cargo.",
    )
    parser.add_argument(
        "--bwrap-bin",
        type=Path,
        help=(
            "Optional prebuilt Linux bwrap executable. If omitted for Linux "
            "targets, bwrap is built with Cargo."
        ),
    )
    parser.add_argument(
        "--polyact-command-runner-bin",
        type=Path,
        help=(
            "Optional prebuilt Windows polyact-command-runner.exe executable. "
            "If omitted for Windows targets, polyact-command-runner is built "
            "with Cargo."
        ),
    )
    parser.add_argument(
        "--polyact-windows-sandbox-setup-bin",
        type=Path,
        help=(
            "Optional prebuilt Windows polyact-windows-sandbox-setup.exe "
            "executable. If omitted for Windows targets, "
            "polyact-windows-sandbox-setup is built with Cargo."
        ),
    )
    parser.add_argument(
        "--rg-bin",
        type=Path,
        help=(
            "Optional local ripgrep executable override instead of fetching from "
            "scripts/polyact_package/rg."
        ),
    )
    return parser


def main() -> int:
    args = parse_args()
    package_dir = assemble_package(args)
    archive_package(package_dir, args)
    return 0


def assemble_package(args: argparse.Namespace) -> Path:
    """Build the directory before optional downstream additions and archiving."""
    spec = TARGET_SPECS[getattr(args, "target", None) or default_target()]
    variant = PACKAGE_VARIANTS[args.variant]
    if args.entrypoint_bin is not None:
        # The archive builder can supply a target-qualified release binary.
        expected = variant.entrypoint_name(spec)
        qualified = f"{variant.executable_stem}-{spec.target}{spec.exe_suffix}"
        if args.entrypoint_bin.name not in (expected, qualified):
            raise RuntimeError(
                f"Expected --entrypoint-bin named {expected} or {qualified}, "
                f"got {args.entrypoint_bin.name}."
            )
    package_dir_arg = getattr(args, "package_dir", None)
    package_dir = validate_package_output(
        package_dir_arg
        if package_dir_arg is not None
        else Path(tempfile.mkdtemp(prefix="polyact-package-")),
        force=args.force,
    )
    outputs = [package_dir]
    for path in args.archive_output:
        archive = validate_archive_output(package_dir, path, force=args.force)
        if any(
            archive.is_relative_to(out) or out.is_relative_to(archive)
            for out in outputs
        ):
            raise RuntimeError(f"Overlapping package outputs: {archive}")
        outputs.append(archive)
    protect_inputs(outputs, [REPO_ROOT, Path.cwd()])
    protect_inputs(outputs, args.cargo_messages)
    protect_inputs(
        outputs,
        (path for name, path in vars(args).items() if name.endswith("_bin") and path),
    )

    source_outputs = build_source_binaries(
        spec,
        variant,
        cargo=args.cargo,
        profile=args.cargo_profile,
        entrypoint_bin=resolve_optional_input_path(
            args.entrypoint_bin,
            "prebuilt entrypoint executable",
            "--entrypoint-bin",
        ),
        code_mode_host_bin=resolve_optional_input_path(
            args.code_mode_host_bin,
            "prebuilt code-mode host executable",
            "--code-mode-host-bin",
        ),
        exec_server_bin=resolve_optional_input_path(
            args.exec_server_bin,
            "prebuilt executor executable",
            "--exec-server-bin",
        ),
        bwrap_bin=resolve_optional_input_path(
            args.bwrap_bin,
            "prebuilt Linux bwrap executable",
            "--bwrap-bin",
        ),
        polyact_command_runner_bin=resolve_optional_input_path(
            args.polyact_command_runner_bin,
            "prebuilt Windows polyact-command-runner.exe executable",
            "--polyact-command-runner-bin",
        ),
        polyact_windows_sandbox_setup_bin=resolve_optional_input_path(
            args.polyact_windows_sandbox_setup_bin,
            "prebuilt Windows polyact-windows-sandbox-setup.exe executable",
            "--polyact-windows-sandbox-setup-bin",
        ),
    )
    inputs = PackageInputs(
        entrypoint_bin=source_outputs.entrypoint_bin,
        code_mode_host_bin=source_outputs.code_mode_host_bin,
        exec_server_bin=source_outputs.exec_server_bin,
        rg_bin=resolve_rg_bin(spec, args.rg_bin),
        bwrap_bin=source_outputs.bwrap_bin,
        polyact_command_runner_bin=source_outputs.polyact_command_runner_bin,
        polyact_windows_sandbox_setup_bin=source_outputs.polyact_windows_sandbox_setup_bin,
    )
    protect_inputs(outputs, (path for path in vars(inputs).values() if path))
    for log in args.cargo_messages:
        with log.open("rb") as stream:
            source_outputs.manifests.update(artifact_manifests(stream))
    if args.cargo_profile == "release" and not source_outputs.manifests:
        print(
            "Warning: no Rust dependency notices. Supply --cargo-messages before distribution."
        )
    with staged_package_dir(package_dir, force=args.force) as stage:
        build_package_dir(
            stage,
            args.package_version,
            variant,
            spec,
            inputs,
            manifests=source_outputs.manifests,
        )
        if (
            spec.is_linux
            and bwrap_digest(stage / "polyact-resources/bwrap")
            != source_outputs.bwrap_sha256
        ):
            raise RuntimeError("bwrap changed between build and package assembly")
        for filename, prebuilt in (
            (variant.entrypoint_name(spec), args.entrypoint_bin),
            (f"polyact-code-mode-host{spec.exe_suffix}", args.code_mode_host_bin),
            (f"polyact-exec-server{spec.exe_suffix}", args.exec_server_bin),
        ):
            if args.strip == "all" or (
                args.strip == "auto"
                and args.cargo_profile == "release"
                and prebuilt is None
            ):
                strip_binary(stage / "bin" / filename, spec, tool=args.strip_tool)
        validate_package_dir(stage, variant, spec)
    return package_dir


def archive_package(package_dir: Path, args: argparse.Namespace) -> None:
    for archive_output in args.archive_output:
        write_archive(package_dir, archive_output, force=args.force)
        print(f"Built {args.variant} package archive at {archive_output.resolve()}")

    print(f"Built {args.variant} package directory at {package_dir}")


def resolve_optional_input_path(
    explicit_path: Path | None,
    description: str,
    flag_name: str,
) -> Path | None:
    if explicit_path is None:
        return None

    return resolve_input_path(explicit_path, description, flag_name)
