#!/usr/bin/env python3
# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
"""Stage and optionally pack the private @polyact/cli npm module."""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts" / "install"))

from polyact_installer import MANIFEST
from polyact_installer import copy_package
from polyact_installer import host_targets
from polyact_installer import validate

SCRIPT_DIR = Path(__file__).resolve().parent
POLYACT_CLI_ROOT = SCRIPT_DIR.parent
REPO_ROOT = POLYACT_CLI_ROOT.parent
RESPONSES_API_PROXY_NPM_ROOT = REPO_ROOT / "polyact-rs" / "responses-api-proxy" / "npm"
POLYACT_SDK_ROOT = REPO_ROOT / "sdk" / "typescript"
POLYACT_NPM_NAME = "@polyact/cli"
POLYACT_PACKAGE_COMPONENT = "polyact-package"

# `npm_name` is the local optional-dependency alias consumed by `bin/polyact.js`.
# The underlying package published to npm is always `@polyact/cli`.
POLYACT_PLATFORM_PACKAGES: dict[str, dict[str, str]] = {
    "polyact-linux-x64": {
        "npm_name": "@polyact/cli-linux-x64",
        "npm_tag": "linux-x64",
        "target_triple": "x86_64-unknown-linux-musl",
        "os": "linux",
        "cpu": "x64",
    },
    "polyact-linux-arm64": {
        "npm_name": "@polyact/cli-linux-arm64",
        "npm_tag": "linux-arm64",
        "target_triple": "aarch64-unknown-linux-musl",
        "os": "linux",
        "cpu": "arm64",
    },
    "polyact-darwin-x64": {
        "npm_name": "@polyact/cli-darwin-x64",
        "npm_tag": "darwin-x64",
        "target_triple": "x86_64-apple-darwin",
        "os": "darwin",
        "cpu": "x64",
    },
    "polyact-darwin-arm64": {
        "npm_name": "@polyact/cli-darwin-arm64",
        "npm_tag": "darwin-arm64",
        "target_triple": "aarch64-apple-darwin",
        "os": "darwin",
        "cpu": "arm64",
    },
    "polyact-win32-x64": {
        "npm_name": "@polyact/cli-win32-x64",
        "npm_tag": "win32-x64",
        "target_triple": "x86_64-pc-windows-msvc",
        "os": "win32",
        "cpu": "x64",
    },
    "polyact-win32-arm64": {
        "npm_name": "@polyact/cli-win32-arm64",
        "npm_tag": "win32-arm64",
        "target_triple": "aarch64-pc-windows-msvc",
        "os": "win32",
        "cpu": "arm64",
    },
}

PACKAGE_EXPANSIONS: dict[str, list[str]] = {
    "polyact": ["polyact", *POLYACT_PLATFORM_PACKAGES],
}

PACKAGE_NATIVE_COMPONENTS: dict[str, list[str]] = {
    "polyact": [],
    "polyact-linux-x64": [POLYACT_PACKAGE_COMPONENT],
    "polyact-linux-arm64": [POLYACT_PACKAGE_COMPONENT],
    "polyact-darwin-x64": [POLYACT_PACKAGE_COMPONENT],
    "polyact-darwin-arm64": [POLYACT_PACKAGE_COMPONENT],
    "polyact-win32-x64": [POLYACT_PACKAGE_COMPONENT],
    "polyact-win32-arm64": [POLYACT_PACKAGE_COMPONENT],
    "polyact-responses-api-proxy": ["polyact-responses-api-proxy"],
    "polyact-sdk": [],
}

PACKAGE_TARGET_FILTERS: dict[str, str] = {
    package_name: package_config["target_triple"]
    for package_name, package_config in POLYACT_PLATFORM_PACKAGES.items()
}

PACKAGE_CHOICES = tuple(PACKAGE_NATIVE_COMPONENTS)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Build or stage the PolyAct CLI npm package."
    )
    parser.add_argument(
        "--package",
        choices=PACKAGE_CHOICES,
        default="polyact",
        help="Which npm package to stage (default: polyact).",
    )
    parser.add_argument(
        "--version",
        help="Version number to write to package.json inside the staged package.",
    )
    parser.add_argument(
        "--release-version",
        help=("Version to stage for npm release."),
    )
    parser.add_argument(
        "--staging-dir",
        type=Path,
        help=(
            "Directory to stage the package contents. Defaults to a new temporary directory "
            "if omitted. The directory must be empty when provided."
        ),
    )
    parser.add_argument(
        "--tmp",
        dest="staging_dir",
        type=Path,
        help=argparse.SUPPRESS,
    )
    parser.add_argument(
        "--pack-output",
        type=Path,
        help="Path where the generated npm tarball should be written.",
    )
    parser.add_argument(
        "--vendor-src",
        type=Path,
        help="Directory containing pre-installed native binaries to bundle (vendor root).",
    )
    parser.add_argument(
        "--local-package",
        type=Path,
        help="Bundle a local PolyAct CLI package directory for this host, without registry dependencies.",
    )
    parser.add_argument(
        "--with-pi",
        action="store_true",
        help="Include the pi-ai npm dependency in a local package (requires npm registry or cache at build time).",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()

    package = args.package
    version = args.version
    release_version = args.release_version
    if release_version:
        if version and version != release_version:
            raise RuntimeError(
                "--version and --release-version must match when both are provided."
            )
        version = release_version

    local = args.local_package
    if local is not None:
        if package != "polyact" or args.vendor_src or release_version:
            raise RuntimeError(
                "--local-package is for the local CLI only and cannot be combined "
                "with --vendor-src or --release-version."
            )
        local_version = validate(local)
        if version and version != local_version:
            raise RuntimeError("--version must match the local PolyAct package.")
        version = local_version

    if not version:
        raise RuntimeError("Must specify --version or --release-version.")

    staging_dir, created_temp = prepare_staging_dir(args.staging_dir)

    try:
        stage_sources(staging_dir, version, package, local=local, with_pi=args.with_pi)

        vendor_src = args.vendor_src.resolve() if args.vendor_src else None
        native_components = PACKAGE_NATIVE_COMPONENTS.get(package, [])
        target_filter = PACKAGE_TARGET_FILTERS.get(package)

        if native_components:
            if vendor_src is None:
                components_str = ", ".join(native_components)
                raise RuntimeError(
                    "Native components "
                    f"({components_str}) required for package '{package}'. Provide --vendor-src "
                    "pointing to a directory containing pre-installed binaries."
                )

            copy_native_binaries(
                vendor_src,
                staging_dir,
                native_components,
                target_filter={target_filter} if target_filter else None,
            )

        if release_version:
            staging_dir_str = str(staging_dir)
            if package == "polyact":
                print(
                    f"Staged version {version} for release in {staging_dir_str}\n\n"
                    "Verify the CLI:\n"
                    f"    node {staging_dir_str}/bin/polyact.js --version\n"
                    f"    node {staging_dir_str}/bin/polyact.js --help\n\n"
                )
            elif package == "polyact-responses-api-proxy":
                print(
                    f"Staged version {version} for release in {staging_dir_str}\n\n"
                    "Verify the responses API proxy:\n"
                    f"    node {staging_dir_str}/bin/polyact-responses-api-proxy.js --help\n\n"
                )
            elif package in POLYACT_PLATFORM_PACKAGES:
                print(
                    f"Staged version {version} for release in {staging_dir_str}\n\n"
                    "Verify native payload contents:\n"
                    f"    ls {staging_dir_str}/vendor\n\n"
                )
            else:
                print(
                    f"Staged version {version} for release in {staging_dir_str}\n\n"
                    "Verify the SDK contents:\n"
                    f"    ls {staging_dir_str}/dist\n"
                    "    node -e \"import('./dist/index.js').then(() => console.log('ok'))\"\n\n"
                )
        else:
            print(f"Staged package in {staging_dir}")

        if args.pack_output is not None:
            output_path = run_npm_pack(staging_dir, args.pack_output)
            print(f"npm pack output written to {output_path}")
    finally:
        if created_temp:
            # Preserve the staging directory for further inspection.
            pass

    return 0


def prepare_staging_dir(staging_dir: Path | None) -> tuple[Path, bool]:
    if staging_dir is not None:
        staging_dir = staging_dir.resolve()
        staging_dir.mkdir(parents=True, exist_ok=True)
        if any(staging_dir.iterdir()):
            raise RuntimeError(f"Staging directory {staging_dir} is not empty.")
        return staging_dir, False

    temp_dir = Path(tempfile.mkdtemp(prefix="polyact-npm-stage-"))
    return temp_dir, True


def stage_sources(
    staging_dir: Path, version: str, package: str, *, local: Path | None = None,
    with_pi: bool = False,
) -> None:
    package_json: dict
    package_json_path: Path | None = None

    if package == "polyact":
        bin_dir = staging_dir / "bin"
        bin_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(POLYACT_CLI_ROOT / "bin" / "polyact.js", bin_dir / "polyact.js")

        readme_src = REPO_ROOT / "README.md"
        if readme_src.exists():
            shutil.copy2(readme_src, staging_dir / "README.md")

        package_json_path = POLYACT_CLI_ROOT / "package.json"
    elif package in POLYACT_PLATFORM_PACKAGES:
        platform_package = POLYACT_PLATFORM_PACKAGES[package]
        platform_npm_tag = platform_package["npm_tag"]
        platform_version = compute_platform_package_version(version, platform_npm_tag)

        readme_src = REPO_ROOT / "README.md"
        if readme_src.exists():
            shutil.copy2(readme_src, staging_dir / "README.md")

        with open(POLYACT_CLI_ROOT / "package.json", "r", encoding="utf-8") as fh:
            polyact_package_json = json.load(fh)

        package_json = {
            "name": POLYACT_NPM_NAME,
            "private": True,
            "version": platform_version,
            "license": polyact_package_json.get("license", "Apache-2.0"),
            "os": [platform_package["os"]],
            "cpu": [platform_package["cpu"]],
            "files": ["vendor"],
            "repository": polyact_package_json.get("repository"),
        }

        engines = polyact_package_json.get("engines")
        if isinstance(engines, dict):
            package_json["engines"] = engines

        package_manager = polyact_package_json.get("packageManager")
        if isinstance(package_manager, str):
            package_json["packageManager"] = package_manager
    elif package == "polyact-responses-api-proxy":
        bin_dir = staging_dir / "bin"
        bin_dir.mkdir(parents=True, exist_ok=True)
        launcher_src = (
            RESPONSES_API_PROXY_NPM_ROOT / "bin" / "polyact-responses-api-proxy.js"
        )
        shutil.copy2(launcher_src, bin_dir / "polyact-responses-api-proxy.js")

        readme_src = RESPONSES_API_PROXY_NPM_ROOT / "README.md"
        if readme_src.exists():
            shutil.copy2(readme_src, staging_dir / "README.md")

        package_json_path = RESPONSES_API_PROXY_NPM_ROOT / "package.json"
    elif package == "polyact-sdk":
        package_json_path = POLYACT_SDK_ROOT / "package.json"
        stage_polyact_sdk_sources(staging_dir)
    else:
        raise RuntimeError(f"Unknown package '{package}'.")

    if package_json_path is not None:
        with open(package_json_path, "r", encoding="utf-8") as fh:
            package_json = json.load(fh)
        package_json["version"] = version

    material_root = REPO_ROOT
    if package == "polyact" and local is not None:
        # Reuse the native installer's exact layout and file allow-list. In
        # particular, never copy arbitrary files beside a local development build.
        target = json.loads((local / MANIFEST).read_text(encoding="utf-8"))["target"]
        if target not in host_targets():
            raise RuntimeError(
                f"Local package target does not match this host: {target}"
            )
        destination = staging_dir / "vendor" / target
        destination.mkdir(parents=True)
        copy_package(local, destination, None)
        validate(destination)
        material_root = destination
        if sys.platform == "darwin":
            # npm drops empty directories. Keep the canonical resources path.
            (destination / "polyact-resources" / ".keep").touch()
        package_json["files"] = ["bin/polyact.js", "vendor"]
        package_json.pop("optionalDependencies", None)
        package_json["os"] = [sys.platform]
        package_json["cpu"] = ["arm64" if target.startswith("aarch64-") else "x64"]
    elif package == "polyact":
        package_json["files"] = ["bin/polyact.js"]
        package_json["optionalDependencies"] = {
            POLYACT_PLATFORM_PACKAGES[platform_package]["npm_name"]: (
                f"npm:{POLYACT_NPM_NAME}@"
                f"{compute_platform_package_version(version, POLYACT_PLATFORM_PACKAGES[platform_package]['npm_tag'])}"
            )
            for platform_package in PACKAGE_EXPANSIONS["polyact"]
            if platform_package != "polyact"
        }

    elif package == "polyact-sdk":
        scripts = package_json.get("scripts")
        if isinstance(scripts, dict):
            scripts.pop("prepare", None)

        dependencies = package_json.get("dependencies")
        if not isinstance(dependencies, dict):
            dependencies = {}
        dependencies[POLYACT_NPM_NAME] = version
        package_json["dependencies"] = dependencies

    if package == "polyact" and (local is None or with_pi):
        source = POLYACT_CLI_ROOT / "pi"
        bridge = json.loads((source / "package.json").read_text(encoding="utf-8"))
        package_json["dependencies"] = bridge["dependencies"]
        package_json["engines"] = bridge["engines"]
        (staging_dir / "pi").mkdir(exist_ok=True)
        for name in ("bridge.mjs", "adapter.mjs", "catalog.mjs", "cli.mjs"):
            shutil.copy2(source / name, staging_dir / "pi" / name)
            package_json["files"].append(f"pi/{name}")

        if local is not None:
            # npm 11 may re-resolve transitive ranges for local tarball installs.
            # Bundle the npm ci result, and retain the lock for verification.
            package_json["bundleDependencies"] = list(bridge["dependencies"])
            shutil.copy2(source / "NOTICE", staging_dir / "pi" / "NOTICE")
            package_json["files"].append("pi/NOTICE")
            # Rebase the Pi dependency
            # graph onto the CLI so installs use the exact versions tested here.
            lock = json.loads((source / "package-lock.json").read_text(encoding="utf-8"))
            if lock["packages"][""]["dependencies"] != bridge["dependencies"]:
                raise RuntimeError("Refresh the Pi lockfile before packaging")
            lock.update(name=package_json["name"], version=version)
            lock["packages"][""] = {
                key: package_json[key]
                for key in ("name", "version", "dependencies", "engines", "license", "bin", "os", "cpu")
            }
            (staging_dir / "npm-shrinkwrap.json").write_text(
                json.dumps(lock, indent=2) + "\n", encoding="utf-8"
            )
            package_json["files"].append("npm-shrinkwrap.json")

    if package == "polyact" or package in POLYACT_PLATFORM_PACKAGES:
        for name in ("LICENSE", "NOTICE"):
            # The validated native copy includes the platform's assembled notices.
            origin = material_root
            if not (origin / name).is_file():
                origin = REPO_ROOT
            shutil.copyfile(origin / name, staging_dir / name)
            package_json["files"].append(name)

    with open(staging_dir / "package.json", "w", encoding="utf-8") as out:
        json.dump(package_json, out, indent=2)
        out.write("\n")
    if local is not None and with_pi:
        npm = shutil.which("npm")
        if not npm:
            raise RuntimeError("npm is required to bundle Pi dependencies")
        subprocess.run(
            [npm, "ci", "--ignore-scripts", "--no-fund", "--no-audit"],
            cwd=staging_dir,
            check=True,
        )


def compute_platform_package_version(version: str, platform_tag: str) -> str:
    # npm forbids republishing the same package name/version, so each
    # platform-specific tarball needs a unique version string.
    return f"{version}-{platform_tag}"


def run_command(cmd: list[str], cwd: Path | None = None) -> None:
    print("+", " ".join(cmd), flush=True)
    subprocess.run(cmd, cwd=cwd, check=True)


def stage_polyact_sdk_sources(staging_dir: Path) -> None:
    package_root = POLYACT_SDK_ROOT

    run_command(["pnpm", "install", "--frozen-lockfile"], cwd=package_root)
    run_command(["pnpm", "run", "build"], cwd=package_root)

    dist_src = package_root / "dist"
    if not dist_src.exists():
        raise RuntimeError("polyact-sdk build did not produce a dist directory.")

    shutil.copytree(dist_src, staging_dir / "dist")

    readme_src = package_root / "README.md"
    if readme_src.exists():
        shutil.copy2(readme_src, staging_dir / "README.md")

    license_src = REPO_ROOT / "LICENSE"
    if license_src.exists():
        shutil.copy2(license_src, staging_dir / "LICENSE")


def copy_native_binaries(
    vendor_src: Path,
    staging_dir: Path,
    components: list[str],
    target_filter: set[str] | None = None,
) -> None:
    vendor_src = vendor_src.resolve()
    if not vendor_src.exists():
        raise RuntimeError(f"Vendor source directory not found: {vendor_src}")

    components_set = set(components)
    if not components_set:
        return

    vendor_dest = staging_dir / "vendor"
    if vendor_dest.exists():
        shutil.rmtree(vendor_dest)
    vendor_dest.mkdir(parents=True, exist_ok=True)

    copied_targets: set[str] = set()

    for target_dir in vendor_src.iterdir():
        if not target_dir.is_dir():
            continue

        if target_filter is not None and target_dir.name not in target_filter:
            continue

        copied_targets.add(target_dir.name)

        dest_target_dir = vendor_dest / target_dir.name

        if POLYACT_PACKAGE_COMPONENT in components_set:
            if dest_target_dir.exists():
                shutil.rmtree(dest_target_dir)
            shutil.copytree(target_dir, dest_target_dir)
            # standalone exec-server is a binary that is equal to polyact exec-server, do not publish it to npm
            for name in ("polyact-exec-server", "polyact-exec-server.exe"):
                (dest_target_dir / "bin" / name).unlink(missing_ok=True)
            metadata_path = dest_target_dir / "polyact-package.json"
            if metadata_path.is_file():
                metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
                metadata.pop("execServer", None)
                metadata_path.write_text(
                    json.dumps(metadata, indent=2) + "\n", encoding="utf-8"
                )
        else:
            dest_target_dir.mkdir(parents=True, exist_ok=True)

        for component in sorted(components_set - {POLYACT_PACKAGE_COMPONENT}):
            src_component_dir = target_dir / component
            if not src_component_dir.exists():
                raise RuntimeError(
                    f"Missing native component '{component}' in vendor source: {src_component_dir}"
                )

            dest_component_dir = dest_target_dir / component
            if dest_component_dir.exists():
                shutil.rmtree(dest_component_dir)
            shutil.copytree(src_component_dir, dest_component_dir)

    if target_filter is not None:
        missing_targets = sorted(target_filter - copied_targets)
        if missing_targets:
            missing_list = ", ".join(missing_targets)
            raise RuntimeError(
                f"Missing target directories in vendor source: {missing_list}"
            )


def run_npm_pack(staging_dir: Path, output_path: Path) -> Path:
    output_path = output_path.resolve()
    output_path.parent.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix="polyact-npm-pack-") as pack_dir_str:
        pack_dir = Path(pack_dir_str)
        npm_cache_dir = pack_dir / "npm-cache"
        npm_logs_dir = pack_dir / "npm-logs"
        npm_cache_dir.mkdir()
        npm_logs_dir.mkdir()
        env = os.environ.copy()
        env["NPM_CONFIG_CACHE"] = str(npm_cache_dir)
        env["NPM_CONFIG_LOGS_DIR"] = str(npm_logs_dir)
        env["NPM_CONFIG_UPDATE_NOTIFIER"] = "false"
        npm = shutil.which("npm")
        if not npm:
            raise RuntimeError("npm is required to pack the local CLI tarball")
        stdout = subprocess.check_output(
            [
                npm,
                "pack",
                "--offline",
                "--ignore-scripts",
                "--json",
                "--pack-destination",
                str(pack_dir),
            ],
            cwd=staging_dir,
            env=env,
            text=True,
        )
        try:
            pack_output = json.loads(stdout)
        except json.JSONDecodeError as exc:
            raise RuntimeError("Failed to parse npm pack output.") from exc

        if not pack_output:
            raise RuntimeError("npm pack did not produce an output tarball.")

        tarball_name = pack_output[0].get("filename") or pack_output[0].get("name")
        if not tarball_name:
            raise RuntimeError("Unable to determine npm pack output filename.")

        tarball_path = pack_dir / tarball_name
        if not tarball_path.exists():
            raise RuntimeError(f"Expected npm pack output not found: {tarball_path}")

        shutil.move(str(tarball_path), output_path)

    return output_path


if __name__ == "__main__":
    import sys

    sys.exit(main())
