#!/usr/bin/env python3
# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
"""Stage one or more PolyAct npm packages for release."""

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
from contextlib import contextmanager
from dataclasses import dataclass
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path
from typing import Sequence


REPO_ROOT = Path(__file__).resolve().parent.parent
BUILD_SCRIPT = REPO_ROOT / "polyact-cli" / "scripts" / "build_npm_package.py"
GITHUB_REPO = "ringlochid/polyact-cli"
BINARY_TARGETS = (
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
)

_SPEC = importlib.util.spec_from_file_location(
    "polyact_build_npm_package", BUILD_SCRIPT
)
if _SPEC is None or _SPEC.loader is None:
    raise RuntimeError(f"Unable to load module from {BUILD_SCRIPT}")
_BUILD_MODULE = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(_BUILD_MODULE)
PACKAGE_NATIVE_COMPONENTS = getattr(_BUILD_MODULE, "PACKAGE_NATIVE_COMPONENTS", {})
PACKAGE_EXPANSIONS = getattr(_BUILD_MODULE, "PACKAGE_EXPANSIONS", {})
POLYACT_PLATFORM_PACKAGES = getattr(_BUILD_MODULE, "POLYACT_PLATFORM_PACKAGES", {})
POLYACT_PACKAGE_COMPONENT = getattr(
    _BUILD_MODULE, "POLYACT_PACKAGE_COMPONENT", "polyact-package"
)


@dataclass(frozen=True)
class BinaryComponent:
    artifact_prefix: str
    dest_dir: str
    binary_basename: str


@dataclass(frozen=True)
class WorkflowArtifact:
    name: str
    size_in_bytes: int


BINARY_COMPONENTS = {
    "polyact-responses-api-proxy": BinaryComponent(
        artifact_prefix="polyact-responses-api-proxy",
        dest_dir="polyact-responses-api-proxy",
        binary_basename="polyact-responses-api-proxy",
    ),
}


def _gha_enabled() -> bool:
    return os.environ.get("GITHUB_ACTIONS") == "true"


def _gha_escape(value: str) -> str:
    return value.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")


@contextmanager
def _gha_group(title: str):
    if _gha_enabled():
        print(f"::group::{_gha_escape(title)}", flush=True)
    try:
        yield
    finally:
        if _gha_enabled():
            print("::endgroup::", flush=True)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--release-version",
        required=True,
        help="Version to stage (e.g. 0.1.0 or 0.1.0-alpha.1).",
    )
    parser.add_argument(
        "--package",
        dest="packages",
        action="append",
        required=True,
        help="Package name to stage. May be provided multiple times.",
    )
    parser.add_argument(
        "--workflow-url",
        help=f"Explicit https://github.com/{GITHUB_REPO}/actions/runs/<id> for remote artifacts. Otherwise staging is local.",
    )
    parser.add_argument(
        "--artifacts-dir",
        type=Path,
        help="Directory containing previously downloaded workflow artifacts.",
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=None,
        help="Directory where npm tarballs should be written (default: dist/npm).",
    )
    parser.add_argument(
        "--keep-staging-dirs",
        action="store_true",
        help="Retain temporary staging directories instead of deleting them.",
    )
    return parser.parse_args()


def native_components_for_package(package: str) -> tuple[str, ...]:
    return tuple(sorted(PACKAGE_NATIVE_COMPONENTS.get(package, [])))


def collect_native_component_sets(packages: list[str]) -> list[tuple[str, ...]]:
    component_sets: list[tuple[str, ...]] = []
    seen: set[tuple[str, ...]] = set()
    for package in packages:
        components = native_components_for_package(package)
        if not components or components in seen:
            continue
        seen.add(components)
        component_sets.append(components)
    return component_sets


def expand_packages(packages: list[str]) -> list[str]:
    expanded: list[str] = []
    for package in packages:
        for expanded_package in PACKAGE_EXPANSIONS.get(package, [package]):
            if expanded_package in expanded:
                continue
            expanded.append(expanded_package)
    return expanded


def workflow_id_from_url(url: str) -> str:
    prefix = f"https://github.com/{GITHUB_REPO}/actions/runs/"
    run_id = url.rstrip("/").removeprefix(prefix)
    if not url.startswith(prefix) or not run_id.isascii() or not run_id.isdecimal():
        raise ValueError(f"Expected a PolyAct workflow URL of the form {prefix}<id>")
    return run_id


def install_from_downloaded_artifacts(
    artifacts_dir: Path,
    components: Sequence[str],
    vendor_dir: Path,
    release_version: str,
) -> None:
    vendor_dir.mkdir(parents=True, exist_ok=True)
    if POLYACT_PACKAGE_COMPONENT in components:
        install_polyact_package_archives(
            artifacts_dir, vendor_dir, BINARY_TARGETS, release_version
        )
    install_binary_components(
        artifacts_dir,
        vendor_dir,
        [BINARY_COMPONENTS[name] for name in components if name in BINARY_COMPONENTS],
    )


def select_target_artifacts(
    workflow_id: str,
    components: Sequence[str],
) -> list[WorkflowArtifact]:
    needs_target_artifacts = POLYACT_PACKAGE_COMPONENT in components or any(
        component in BINARY_COMPONENTS for component in components
    )
    if not needs_target_artifacts:
        return []

    artifacts_by_name = {
        artifact.name: artifact for artifact in list_workflow_artifacts(workflow_id)
    }
    selected_artifacts: list[WorkflowArtifact] = []
    for target in BINARY_TARGETS:
        for artifact_name in [target, f"{target}-unsigned"]:
            artifact = artifacts_by_name.get(artifact_name)
            if artifact is not None:
                selected_artifacts.append(artifact)
                break
        else:
            raise FileNotFoundError(
                f"Expected workflow artifact not found for target {target}"
            )

    return selected_artifacts


def list_workflow_artifacts(workflow_id: str) -> list[WorkflowArtifact]:
    stdout = subprocess.check_output(
        [
            "gh",
            "api",
            f"repos/{GITHUB_REPO}/actions/runs/{workflow_id}/artifacts",
            "--paginate",
            "--jq",
            ".artifacts[] | [.name, .size_in_bytes] | @tsv",
        ],
        text=True,
    )
    artifacts: list[WorkflowArtifact] = []
    for line in stdout.splitlines():
        name, size_in_bytes = line.split("\t", 1)
        artifacts.append(WorkflowArtifact(name=name, size_in_bytes=int(size_in_bytes)))
    return artifacts


def download_artifacts(
    workflow_id: str,
    dest_dir: Path,
    artifacts: Sequence[WorkflowArtifact],
) -> None:
    total_bytes = sum(artifact.size_in_bytes for artifact in artifacts)
    print(
        f"Downloading {len(artifacts)} artifacts ({format_bytes(total_bytes)})",
        flush=True,
    )
    for artifact in artifacts:
        artifact_dir = dest_dir / artifact.name
        artifact_dir.mkdir(parents=True)
        print(
            f"  downloading {artifact.name} ({format_bytes(artifact.size_in_bytes)})",
            flush=True,
        )
        subprocess.check_call(
            [
                "gh",
                "run",
                "download",
                "--name",
                artifact.name,
                "--dir",
                str(artifact_dir),
                "--repo",
                GITHUB_REPO,
                workflow_id,
            ]
        )


def install_polyact_package_archives(
    artifacts_dir: Path,
    vendor_dir: Path,
    targets: Sequence[str],
    release_version: str,
) -> None:
    if not targets:
        return

    print(
        "Installing PolyAct package archives for targets: " + ", ".join(targets),
        flush=True,
    )
    max_workers = min(len(targets), max(1, (os.cpu_count() or 1)))
    with ThreadPoolExecutor(max_workers=max_workers) as executor:
        futures = {
            executor.submit(
                install_single_polyact_package_archive,
                artifacts_dir,
                vendor_dir,
                target,
                release_version,
            ): target
            for target in targets
        }
        for future in as_completed(futures):
            installed_path = future.result()
            print(f"  installed {installed_path}", flush=True)


def install_single_polyact_package_archive(
    artifacts_dir: Path,
    vendor_dir: Path,
    target: str,
    release_version: str,
) -> Path:
    artifact_subdir = artifact_dir_for_target(artifacts_dir, target)
    archive_path = artifact_subdir / f"polyact-package-{target}.tar.gz"
    if not archive_path.exists():
        raise FileNotFoundError(f"Expected package archive not found: {archive_path}")

    dest_dir = vendor_dir / target
    dest_dir.mkdir(parents=True)

    with tarfile.open(archive_path, "r:gz") as archive:
        archive.extractall(dest_dir, filter="data")

    manifest = dest_dir / "polyact-package.json"
    expected = {
        "target": target,
        "version": release_version,
        "variant": "polyact",
        "layoutVersion": 1,
    }
    if manifest.is_symlink() or not manifest.is_file():
        raise ValueError(f"Missing PolyAct package metadata in {archive_path}")
    metadata = json.loads(manifest.read_text(encoding="utf-8"))
    if not isinstance(metadata, dict) or any(
        metadata.get(key) != value for key, value in expected.items()
    ):
        raise ValueError(
            f"Expected a PolyAct {release_version} package for {target} in {archive_path}"
        )

    return dest_dir


def install_binary_components(
    artifacts_dir: Path,
    vendor_dir: Path,
    selected_components: Sequence[BinaryComponent],
) -> None:
    for component in selected_components:
        component_targets = list(BINARY_TARGETS)

        print(
            f"Installing {component.binary_basename} binaries for targets: "
            + ", ".join(component_targets),
            flush=True,
        )
        max_workers = min(len(component_targets), max(1, (os.cpu_count() or 1)))
        with ThreadPoolExecutor(max_workers=max_workers) as executor:
            futures = {
                executor.submit(
                    install_single_binary,
                    artifacts_dir,
                    vendor_dir,
                    target,
                    component,
                ): target
                for target in component_targets
            }
            for future in as_completed(futures):
                installed_path = future.result()
                print(f"  installed {installed_path}", flush=True)


def install_single_binary(
    artifacts_dir: Path,
    vendor_dir: Path,
    target: str,
    component: BinaryComponent,
) -> Path:
    artifact_subdir = artifact_dir_for_target(artifacts_dir, target)
    archive_path = binary_archive_path(
        artifact_subdir, component.artifact_prefix, target
    )

    dest_dir = vendor_dir / target / component.dest_dir
    dest_dir.mkdir(parents=True, exist_ok=True)

    binary_name = (
        f"{component.binary_basename}.exe"
        if "windows" in target
        else component.binary_basename
    )
    dest = dest_dir / binary_name
    dest.unlink(missing_ok=True)
    extract_zstd_archive(archive_path, dest)
    if "windows" not in target:
        dest.chmod(0o755)
    return dest


def binary_archive_path(artifact_dir: Path, artifact_prefix: str, target: str) -> Path:
    archive_names = [archive_name_for_target(artifact_prefix, target)]
    if artifact_dir.name == f"{target}-unsigned":
        archive_names.append(
            archive_name_for_target(artifact_prefix, f"{target}-unsigned")
        )

    for archive_name in archive_names:
        archive_path = artifact_dir / archive_name
        if archive_path.exists():
            return archive_path

    raise FileNotFoundError(
        f"Expected artifact not found: {artifact_dir / archive_names[0]}"
    )


def archive_name_for_target(artifact_prefix: str, target: str) -> str:
    if "windows" in target:
        return f"{artifact_prefix}-{target}.exe.zst"
    return f"{artifact_prefix}-{target}.zst"


def artifact_dir_for_target(artifacts_dir: Path, target: str) -> Path:
    for artifact_name in [target, f"{target}-unsigned"]:
        artifact_dir = artifacts_dir / artifact_name
        if artifact_dir.is_dir():
            return artifact_dir

    return artifacts_dir / target


def extract_zstd_archive(archive_path: Path, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)

    subprocess.check_call(["zstd", "-f", "-d", str(archive_path), "-o", str(dest)])


def format_bytes(size_in_bytes: int) -> str:
    value = float(size_in_bytes)
    for unit in ["B", "KiB", "MiB"]:
        if value < 1024:
            return f"{value:.1f} {unit}"
        value /= 1024
    return f"{value:.1f} GiB"


def run_command(cmd: list[str]) -> None:
    print("+", " ".join(cmd), flush=True)
    subprocess.run(cmd, cwd=REPO_ROOT, check=True)


def tarball_name_for_package(package: str, version: str) -> str:
    if package in POLYACT_PLATFORM_PACKAGES:
        platform = package.removeprefix("polyact-")
        return f"polyact-npm-{platform}-{version}.tgz"
    return f"{package}-npm-{version}.tgz"


def main() -> int:
    args = parse_args()

    packages = expand_packages(list(args.packages))
    native_component_sets = collect_native_component_sets(packages)
    if args.workflow_url:
        workflow_id_from_url(args.workflow_url)
    elif native_component_sets and args.artifacts_dir is None:
        raise SystemExit(
            "Native staging requires --artifacts-dir or an explicit PolyAct --workflow-url. "
            "For a local CLI use polyact-cli/scripts/build_npm_package.py --local-package DIR."
        )

    output_dir = args.output_dir or (REPO_ROOT / "dist" / "npm")
    output_dir.mkdir(parents=True, exist_ok=True)

    runner_temp = Path(os.environ.get("RUNNER_TEMP", tempfile.gettempdir()))

    print("Expanded packages: " + ", ".join(packages), flush=True)
    if native_component_sets:
        component_sets = [
            "(" + ", ".join(components) + ")" for components in native_component_sets
        ]
        print(
            "Native component sets: " + ", ".join(component_sets),
            flush=True,
        )

    vendor_temp_roots: list[Path] = []
    vendor_src_by_components: dict[tuple[str, ...], Path] = {}
    artifacts_temp_root: Path | None = None
    remove_artifacts_temp_root = False
    staging_jobs: list[tuple[Path, list[str], str]] = []

    try:
        if native_component_sets:
            if args.workflow_url:
                # Never mix a selected run with an earlier or partial download.
                # All component sets in this invocation share this one download.
                workflow_id = workflow_id_from_url(args.workflow_url)
                parent = args.artifacts_dir or runner_temp
                parent.mkdir(parents=True, exist_ok=True)
                artifacts_temp_root = Path(
                    tempfile.mkdtemp(prefix=f"npm-run-{workflow_id}-", dir=parent)
                )
                remove_artifacts_temp_root = True
                needed = sorted(
                    {name for group in native_component_sets for name in group}
                )
                with _gha_group(
                    f"Download native artifacts from workflow {workflow_id}"
                ):
                    artifacts = select_target_artifacts(workflow_id, needed)
                    download_artifacts(workflow_id, artifacts_temp_root, artifacts)
            else:
                artifacts_temp_root = args.artifacts_dir.resolve()

            print(f"Using artifact cache at {artifacts_temp_root}", flush=True)
            for components in native_component_sets:
                vendor_temp_root = Path(
                    tempfile.mkdtemp(prefix="npm-native-", dir=runner_temp)
                )
                vendor_temp_roots.append(vendor_temp_root)
                print(
                    "Installing native components "
                    + ", ".join(components)
                    + f" into {vendor_temp_root}",
                    flush=True,
                )
                install_from_downloaded_artifacts(
                    artifacts_temp_root,
                    components,
                    vendor_temp_root / "vendor",
                    args.release_version,
                )
                vendor_src_by_components[components] = vendor_temp_root / "vendor"

        for package in packages:
            staging_dir = Path(
                tempfile.mkdtemp(prefix=f"npm-stage-{package}-", dir=runner_temp)
            )
            pack_output = output_dir / tarball_name_for_package(
                package, args.release_version
            )
            print(f"Staging {package} in {staging_dir}", flush=True)

            cmd = [
                sys.executable,
                str(BUILD_SCRIPT),
                "--package",
                package,
                "--release-version",
                args.release_version,
                "--staging-dir",
                str(staging_dir),
                "--pack-output",
                str(pack_output),
            ]

            vendor_src = vendor_src_by_components.get(
                native_components_for_package(package)
            )
            if vendor_src is not None:
                cmd.extend(["--vendor-src", str(vendor_src)])

            staging_jobs.append(
                (staging_dir, cmd, f"Staged {package} at {pack_output}")
            )

        max_workers = min(len(staging_jobs), os.cpu_count() or 1)
        with ThreadPoolExecutor(max_workers=max_workers) as executor:
            futures = {
                executor.submit(run_command, cmd): staging_dir
                for staging_dir, cmd, _message in staging_jobs
            }
            for future in as_completed(futures):
                try:
                    future.result()
                finally:
                    if not args.keep_staging_dirs:
                        shutil.rmtree(futures[future], ignore_errors=True)
    finally:
        if not args.keep_staging_dirs:
            for staging_dir, _cmd, _message in staging_jobs:
                shutil.rmtree(staging_dir, ignore_errors=True)
            for vendor_temp_root in vendor_temp_roots:
                shutil.rmtree(vendor_temp_root, ignore_errors=True)
        if remove_artifacts_temp_root and artifacts_temp_root is not None:
            shutil.rmtree(artifacts_temp_root, ignore_errors=True)

    for _staging_dir, _cmd, message in staging_jobs:
        print(message, flush=True)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
