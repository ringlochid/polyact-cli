"""Exercise the package builder, native installer and both visible commands offline."""

from __future__ import annotations

import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import polyact_installer as installer

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
WIN = os.name == "nt"
SUFFIX = ".exe" if WIN else ""
CMD = ".cmd" if WIN else ""


class InstallTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="PolyAct test ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.prefix = self.root / "install path"
        self.package = self.root / "build output"
        self.zip = self.root / "PolyAct.zip"
        self.tar = self.root / "PolyAct.tar.gz"
        self.entry = self.root / f"polyact{SUFFIX}"
        self.env = dict(os.environ, POLYACT_REPO_ROOT=str(REPO))
        self.env["HOME"] = str(self.root)
        self.env["CODEX_HOME"] = str(self.root / "upstream home")
        self.env["POLYACT_HOME"] = str(self.root / "experimental home")
        for key in ("CODEX_HOME", "POLYACT_HOME"):
            home = Path(self.env[key])
            home.mkdir()
            (home / "auth.json").write_text("untouched")
        if WIN:
            # A local, harmless native executable that can locate the other alias.
            shutil.copyfile(
                Path(os.environ["SystemRoot"]) / "System32/where.exe", self.entry
            )
        else:
            self.entry.write_text('#!/bin/sh\nprintf "%s\\n" "$1"\nexit "$2"\n')
            self.entry.chmod(0o755)
        self.build()

    def build(self, entry=None, expect_success=True):
        flags = ["--code-mode-host-bin", "--exec-server-bin", "--rg-bin"]
        if WIN:
            flags.extend(
                ["--polyact-command-runner-bin", "--polyact-windows-sandbox-setup-bin"]
            )
        elif sys.platform == "linux":
            flags.append("--bwrap-bin")
        command = [
            sys.executable,
            "-B",
            str(REPO / "scripts/build_polyact_package.py"),
            "--variant",
            "polyact",
            "--entrypoint-bin",
            str(entry or self.entry),
            "--package-dir",
            str(self.package),
            "--package-version",
            "0.1.0",
            "--archive-output",
            str(self.zip),
            "--archive-output",
            str(self.tar),
        ]
        for flag in flags:
            command.extend([flag, str(self.entry)])
        self.run_command(command, expect_success)

    def run_command(self, command, success=True, *, timeout=40):
        result = subprocess.run(
            command,
            cwd=self.root,
            env=self.env,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=timeout,
        )
        self.assertEqual(
            result.returncode == 0, success, (command, result.stdout, result.stderr)
        )
        return result

    def run_installer(self, package=None, *, checksum=None, success=True):
        if WIN:
            command = [
                shutil.which("pwsh") or "powershell.exe",
                "-NoProfile",
                "-NonInteractive",
                "-File",
                str(HERE / "install.ps1"),
                "-Prefix",
                str(self.prefix),
            ]
            command += ["-Package", str(package)] if package else ["-Rollback"]
            if checksum is not None:
                command += ["-Sha256", checksum]
        else:
            command = ["sh", str(HERE / "install.sh"), "--prefix", str(self.prefix)]
            command += [str(package)] if package else ["--rollback"]
            if checksum is not None:
                command += ["--sha256", checksum]
        return self.run_command(command, success)

    def active(self):
        release = (self.prefix / "current").read_text().splitlines()[0]
        return self.prefix / "releases" / release

    def change_manifest(self, **settings):
        path = self.package / installer.MANIFEST
        data = json.loads(path.read_bytes())
        data.update(settings)
        path.write_text(json.dumps(data))

    def test_install_upgrade_and_rollback(self):
        upstream = self.prefix / "bin" / f"codex{SUFFIX}"
        upstream.parent.mkdir(parents=True)
        upstream.write_bytes(b"existing installation")
        digest = hashlib.sha256(self.zip.read_bytes()).hexdigest()
        self.run_installer(self.zip, checksum=digest)
        first = self.active()
        self.assertEqual(installer.validate(first), "0.1.0")
        for name in installer.MATERIALS:
            self.assertEqual((first / name).read_bytes(), (self.package / name).read_bytes())
        self.assert_launchers(self.prefix / "bin")
        self.change_manifest(version="0.2.0")
        self.run_installer(self.package)
        self.assertEqual(installer.validate(self.active()), "0.2.0")
        updated = self.active()
        self.assert_launchers(self.prefix / "bin")
        # Reinstalling the active build also repairs an older LF-only
        # Windows selection without losing the rollback slot.
        (self.prefix / "current").write_bytes(f"{updated.name}\n{first.name}\n".encode("ascii"))
        installer.install(self.prefix, self.package, None)
        self.assertEqual(self.active(), updated)
        self.assert_launchers(self.prefix / "bin")
        self.run_installer()
        self.assertEqual(self.active(), first)
        self.assert_launchers(self.prefix / "bin")
        self.run_installer(self.tar)
        self.assertEqual(installer.validate(self.active()), "0.1.0")
        self.assertEqual(set((self.prefix / "releases").iterdir()), {first, updated})
        self.assertEqual(upstream.read_bytes(), b"existing installation")
        for key in ("CODEX_HOME", "POLYACT_HOME"):
            home = Path(self.env[key])
            self.assertEqual(list(home.iterdir()), [home / "auth.json"])
            self.assertEqual((home / "auth.json").read_text(), "untouched")

    def assert_launchers(self, commands):
        self.env["PATH"] = str(commands) + os.pathsep + self.env["PATH"]
        for name in ("polyact", "pa"):
            self.assertTrue((commands / (name + CMD)).is_file())
            if WIN:
                result = self.run_command(["cmd.exe", "/d", "/c", name, "pa.cmd"])
                self.assertIn("pa.cmd", result.stdout)
                self.run_command(
                    ["cmd.exe", "/d", "/c", name, "no-such-polyact-file.xyz"], False
                )
            else:
                result = self.run_command([name, "argument with spaces", "13"], False)
                self.assertEqual(result.stdout, "argument with spaces\n")
                self.assertEqual(result.returncode, 13)

    @unittest.skipUnless(shutil.which("npm"), "npm is needed for the local tarball")
    def test_local_pi_archive_pins_the_tested_dependency_graph(self):
        tarball = self.root / "polyact-pi.tgz"
        # This fixture installs and packs the whole locked Pi dependency tree.
        # Cold npm caches and Windows filesystem scans can take several minutes.
        self.run_command([
            sys.executable, "-B", str(REPO / "polyact-cli/scripts/build_npm_package.py"),
            "--local-package", str(self.package), "--with-pi",
            "--staging-dir", str(self.root / "pi-stage"), "--pack-output", str(tarball),
        ], timeout=600)
        with tarfile.open(tarball) as archive:
            lock = json.load(archive.extractfile("package/npm-shrinkwrap.json"))
            upstream = json.loads((REPO / "polyact-cli/pi/package-lock.json").read_bytes())
            self.assertEqual(lock["name"], "@polyact/cli")
            self.assertEqual(lock["packages"].pop("")["version"], "0.1.0")
            upstream["packages"].pop("")
            self.assertEqual(lock["packages"], upstream["packages"])
            bundled = {}
            for member in archive:
                path = member.name.removeprefix("package/").removesuffix("/package.json")
                if path in lock["packages"] and member.name.endswith("/package.json"):
                    bundled[path] = json.load(archive.extractfile(member))["version"]
            self.assertEqual(
                bundled, {path: info["version"] for path, info in lock["packages"].items()}
            )
            self.assertIn("package/pi/NOTICE", archive.getnames())
            for name in ("LICENSE", "NOTICE"):
                self.assertEqual(archive.extractfile("package/" + name).read(), (self.package / name).read_bytes())

    @unittest.skipUnless(shutil.which("npm"), "npm is needed for the local tarball")
    def test_local_npm_tarball_runs_both_commands_offline(self):
        tarball = self.root / "polyact.tgz"
        self.env.update(
            NPM_CONFIG_OFFLINE="true",
            NPM_CONFIG_UPDATE_NOTIFIER="false",
            NPM_CONFIG_CACHE=str(self.root / "cache"),
        )
        self.run_command(
            [
                sys.executable,
                "-B",
                str(REPO / "polyact-cli/scripts/build_npm_package.py"),
                "--local-package",
                str(self.package),
                "--staging-dir",
                str(self.root / "staged"),
                "--pack-output",
                str(tarball),
            ]
        )
        self.run_command(
            [
                shutil.which("npm"),
                "install",
                "--offline",
                "--no-audit",
                "--no-fund",
                "--ignore-scripts",
                "--prefix",
                str(self.prefix),
                str(tarball),
            ]
        )
        modules = self.prefix / "node_modules"
        package = modules / "@polyact" / "cli"
        meta = json.loads((package / "package.json").read_bytes())
        self.assertTrue(meta["private"])
        self.assertEqual(meta["version"], "0.1.0")
        self.assertNotIn("optionalDependencies", meta)
        self.assertEqual(set(meta["bin"]), {"polyact", "pa"})
        runtime = next((package / "vendor").iterdir())
        self.assertEqual(installer.validate(runtime), "0.1.0")
        self.assert_launchers(modules / ".bin")

    def test_checksum_and_invalid_metadata_preserve_selection(self):
        self.run_installer(self.package)
        before = self.active()
        self.run_installer(self.tar, checksum="0" * 64, success=False)
        self.assertEqual(self.active(), before)
        for field, value in (
            ("variant", "codex"),
            ("entrypoint", "bin/codex"),
            ("version", "../outside"),
            ("target", "unsupported"),
        ):
            with self.subTest(field=field):
                manifest = self.package / installer.MANIFEST
                saved = manifest.read_bytes()
                self.change_manifest(**{field: value})
                with self.assertRaises(ValueError):
                    installer.install(self.prefix, self.package, None)
                manifest.write_bytes(saved)
                self.assertEqual(self.active(), before)
        (self.package / installer.EXEC_SERVER).unlink()
        self.run_installer(self.package, success=False)
        self.assertEqual(self.active(), before)
        self.run_installer(success=False)

    def test_collision_and_concurrent_install(self):
        commands = self.prefix / "bin"
        commands.mkdir(parents=True)
        pa = commands / ("pa" + CMD)
        pa.write_bytes(b"mine")
        with self.assertRaisesRegex(ValueError, "unrelated"):
            installer.install(self.prefix, self.package, None)
        self.assertEqual(pa.read_bytes(), b"mine")
        self.assertFalse((commands / ("polyact" + CMD)).exists())
        with installer.install_lock(self.prefix):
            with self.assertRaisesRegex(ValueError, "locked"):
                installer.install(self.prefix, self.package, None)

    def test_failed_switch_keeps_current_and_cleans_staging(self):
        installer.install(self.prefix, self.package, None)
        before = self.active()
        self.change_manifest(version="0.2.0")
        with patch.object(
            installer.os, "replace", side_effect=OSError("simulated failure")
        ):
            with self.assertRaisesRegex(OSError, "simulated failure"):
                installer.install(self.prefix, self.package, None)
        self.assertEqual(self.active(), before)
        self.assertEqual(list((self.prefix / "releases").iterdir()), [before])
        self.assertFalse(list(self.prefix.glob(".stage-*")))

    def test_process_death_releases_install_lock(self):
        self.prefix.mkdir()
        code = """
import os, sys
from pathlib import Path
sys.path.insert(0, sys.argv[1])
import polyact_installer as installer
with installer.install_lock(Path(sys.argv[2])):
    os._exit(0)
"""
        self.run_command(
            [sys.executable, "-I", "-B", "-c", code, str(HERE), str(self.prefix)]
        )
        with installer.install_lock(self.prefix):
            with self.assertRaisesRegex(ValueError, "locked"):
                with installer.install_lock(self.prefix):
                    self.fail("second installer acquired an active lock")

    @unittest.skipIf(WIN, "POSIX executable permissions")
    def test_reinstall_and_rollback_restore_executable_permissions(self):
        installer.install(self.prefix, self.package, None)
        first = self.active()
        files = [first / name for name in installer.runtime_files()]
        files.extend(self.prefix / "bin" / command for command in ("pa", "polyact"))
        for path in files:
            path.chmod(0o644)
        installer.install(self.prefix, self.package, None)
        self.assertEqual(self.active(), first)
        self.assertTrue(all(os.access(path, os.X_OK) for path in files))

        self.change_manifest(version="0.2.0")
        installer.install(self.prefix, self.package, None)
        (first / installer.ENTRY).chmod(0o600)
        installer.install(self.prefix, None, None)
        self.assertEqual(self.active(), first)
        self.assertTrue(os.access(first / installer.ENTRY, os.X_OK))

    def test_rejects_unexpected_archive_entries_and_links(self):
        with zipfile.ZipFile(self.zip, "a") as archive:
            archive.writestr("../outside", b"no")
        with self.assertRaisesRegex(ValueError, "ZIP entry"):
            installer.install(self.prefix, self.zip, None)
        with tarfile.open(self.tar, "w:gz") as archive:
            link = tarfile.TarInfo(installer.ENTRY)
            link.type = tarfile.SYMTYPE
            link.linkname = "elsewhere"
            archive.addfile(link)
        with self.assertRaisesRegex(ValueError, "tar entry"):
            installer.install(self.prefix, self.tar, None)
        self.assertFalse((self.prefix / "current").exists())
        self.assertFalse(list(self.root.rglob("outside")))

    def test_builder_rejects_upstream_entrypoint(self):
        upstream = self.root / ("codex" + SUFFIX)
        shutil.copyfile(self.entry, upstream)
        upstream.chmod(0o755)
        self.build(upstream, expect_success=False)
        self.assertEqual(installer.validate(self.package), "0.1.0")

    def test_apple_silicon_target(self):
        with (
            patch.object(installer, "WINDOWS", False),
            patch.object(sys, "platform", "darwin"),
            patch.object(platform, "machine", return_value="arm64"),
        ):
            self.assertEqual(installer.host_targets(), {"aarch64-apple-darwin"})


if __name__ == "__main__":
    unittest.main()
