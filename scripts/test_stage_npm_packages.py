"""Exercise staging without running gh, npm or any downloaded binaries."""

import io
import json
import os
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import stage_npm_packages as staging


class StagingTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.artifacts = self.root / "downloads"
        self.target = "x86_64-unknown-linux-musl"
        self.argv = [
            "stage_npm_packages.py",
            "--package",
            "polyact-linux-x64",
            "--release-version",
            "1.2.3",
            "--artifacts-dir",
            str(self.artifacts),
            "--output-dir",
            str(self.root / "output"),
        ]

    def write_archive(self, directory, **overrides):
        directory.mkdir(parents=True, exist_ok=True)
        metadata = {
            "layoutVersion": 1,
            "variant": "polyact",
            "version": "1.2.3",
            "target": self.target,
            **overrides,
        }
        path = directory / f"polyact-package-{self.target}.tar.gz"
        with tarfile.open(path, mode="w:gz") as archive:
            contents = json.dumps(metadata).encode()
            info = tarfile.TarInfo("polyact-package.json")
            info.size = len(contents)
            archive.addfile(info, io.BytesIO(contents))
        return path

    def test_workflow_download_isolated_from_old_or_partial_targets(self):
        old = self.write_archive(self.artifacts / self.target, version="1.0.0")
        old_content = old.read_bytes()
        self.argv.extend(
            [
                "--workflow-url",
                f"https://github.com/{staging.GITHUB_REPO}/actions/runs/12",
            ]
        )

        def download(command):
            folder = Path(command[command.index("--dir") + 1])
            self.assertNotEqual(folder, old.parent)
            self.assertEqual(command[-1], "12")
            self.write_archive(folder)

        with (
            patch.dict(os.environ, RUNNER_TEMP=str(self.root)),
            patch.object(sys, "argv", self.argv),
            patch.object(staging, "BINARY_TARGETS", (self.target,)),
            patch.object(
                staging,
                "list_workflow_artifacts",
                return_value=[staging.WorkflowArtifact(self.target, 1)],
            ),
            patch.object(
                staging.subprocess, "check_call", side_effect=download
            ) as downloaded,
            patch.object(staging, "run_command") as run,
        ):
            self.assertEqual(staging.main(), 0)
            downloaded.assert_called_once()
            run.assert_called_once()
        self.assertEqual(old.read_bytes(), old_content)
        self.assertEqual(list(self.artifacts.iterdir()), [old.parent])

    def test_local_artifacts_must_match_release_and_platform_before_pack(self):
        with (
            patch.dict(os.environ, RUNNER_TEMP=str(self.root)),
            patch.object(sys, "argv", self.argv),
            patch.object(staging, "BINARY_TARGETS", (self.target,)),
            patch.object(
                staging,
                "list_workflow_artifacts",
                side_effect=AssertionError("offline"),
            ),
            patch.object(staging, "run_command") as run,
        ):
            for mismatch in (
                {"version": "1.0.0"},
                {"target": "other"},
                {"variant": "other"},
            ):
                with self.subTest(mismatch=mismatch):
                    self.write_archive(self.artifacts / self.target, **mismatch)
                    with self.assertRaisesRegex(ValueError, "Expected a PolyAct"):
                        staging.main()
            run.assert_not_called()
