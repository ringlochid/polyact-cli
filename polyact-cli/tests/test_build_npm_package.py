# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
"""Check the contents of npm archives staged from canonical release packages."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "polyact-cli" / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))

import stage_npm_packages as staging
from build_npm_package import POLYACT_PLATFORM_PACKAGES

REPO_ROOT = Path(__file__).resolve().parents[2]


class NpmPackageTest(unittest.TestCase):
    def test_staging_never_discovers_or_downloads_upstream_artifacts_by_default(self):
        argv = [
            "stage_npm_packages.py",
            "--release-version",
            "0.1.0",
            "--package",
            "polyact",
        ]
        with (
            patch.object(sys, "argv", argv),
            patch.object(staging.subprocess, "check_output") as lookup,
            patch.object(staging.subprocess, "check_call") as download,
        ):
            with self.assertRaisesRegex(SystemExit, "--artifacts-dir"):
                staging.main()
            with self.assertRaisesRegex(ValueError, "PolyAct workflow"):
                staging.workflow_id_from_url(
                    "https://github.com/openai/codex/actions/runs/1"
                )
            self.assertEqual(
                staging.workflow_id_from_url(
                    "https://github.com/ringlochid/polyact-cli/actions/runs/123"
                ),
                "123",
            )
            lookup.assert_not_called()
            download.assert_not_called()

    def test_npm_archives_preserve_cli_runtime_without_standalone_executor(
        self,
    ) -> None:
        # Use an installed executable as prebuilt input: packaging must preserve its
        # bytes even when staging a package for another operating system.
        executable = shutil.which("whoami") or sys.executable
        for package, platform in POLYACT_PLATFORM_PACKAGES.items():
            with self.subTest(package=package), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                target = platform["target_triple"]
                source = root / "vendor" / target
                suffix = ".exe" if platform["os"] == "win32" else ""
                metadata = {
                    "layoutVersion": 1,
                    "variant": "polyact",
                    "version": "1.2.3",
                    "target": target,
                    "entrypoint": f"bin/polyact{suffix}",
                    "execServer": f"bin/polyact-exec-server{suffix}",
                    "resourcesDir": "polyact-resources",
                    "pathDir": "polyact-path",
                }
                files = [
                    metadata["entrypoint"],
                    metadata["execServer"],
                    f"bin/polyact-code-mode-host{suffix}",
                    f"polyact-path/rg{suffix}",
                ]
                if platform["os"] == "linux":
                    files.append("polyact-resources/bwrap")
                elif platform["os"] == "win32":
                    files.extend(
                        [
                            "polyact-resources/polyact-command-runner.exe",
                            "polyact-resources/polyact-windows-sandbox-setup.exe",
                        ]
                    )
                for name in files:
                    destination = source / name
                    destination.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy2(executable, destination)
                (source / "polyact-package.json").write_text(json.dumps(metadata))
                original = {
                    path.relative_to(source).as_posix(): path.read_bytes()
                    for path in source.rglob("*")
                    if path.is_file()
                }
                archive_path = root / "package.tgz"
                subprocess.run(
                    [
                        sys.executable,
                        str(
                            REPO_ROOT
                            / "polyact-cli"
                            / "scripts"
                            / "build_npm_package.py"
                        ),
                        "--package",
                        package,
                        "--version",
                        "1.2.3",
                        "--vendor-src",
                        str(source.parent),
                        "--staging-dir",
                        str(root / "staged"),
                        "--pack-output",
                        str(archive_path),
                    ],
                    check=True,
                    capture_output=True,
                )
                with tarfile.open(archive_path, "r:gz") as archive:
                    prefix = f"package/vendor/{target}/"
                    actual = {
                        member.name.removeprefix(prefix): archive.extractfile(
                            member
                        ).read()
                        for member in archive.getmembers()
                        if member.isfile() and member.name.startswith(prefix)
                    }
                expected = original.copy()
                metadata = json.loads(expected.pop("polyact-package.json"))
                expected.pop(metadata.pop("execServer"))
                self.assertEqual(
                    json.loads(actual.pop("polyact-package.json")), metadata
                )
                self.assertEqual(actual, expected)
                self.assertEqual(
                    {
                        path.relative_to(source).as_posix(): path.read_bytes()
                        for path in source.rglob("*")
                        if path.is_file()
                    },
                    original,
                )


if __name__ == "__main__":
    unittest.main()
