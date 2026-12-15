#!/usr/bin/env python3
# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

import argparse
import hashlib
import json
import os
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from polyact_package import archive, cargo
from polyact_package.cli import assemble_package, create_parser, parse_package_version


class PackageSourceTest(unittest.TestCase):
    def test_default_source_build_assembles_the_native_layout(self) -> None:
        targets = {
            "x86_64-unknown-linux-gnu": ["bwrap"],
            "aarch64-pc-windows-msvc": [
                "polyact-command-runner",
                "polyact-windows-sandbox-setup",
            ],
        }
        for target, helpers in targets.items():
            with self.subTest(target=target), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                suffix = ".exe" if "windows" in target else ""
                rg = root / f"rg{suffix}"
                rg.write_bytes(b"rg")
                rg.chmod(0o755)
                args = create_parser().parse_args(
                    [
                        "--target",
                        target,
                        "--package-dir",
                        str(root / "out"),
                        "--rg-bin",
                        str(rg),
                    ]
                )
                expected = [
                    "polyact",
                    "polyact-code-mode-host",
                    "polyact-exec-server",
                    *helpers,
                ]

                def emulate_cargo(
                    command,
                    *,
                    cwd,
                    target=target,
                    root=root,
                    suffix=suffix,
                    expected=expected,
                    **kwargs,
                ):
                    self.assertEqual(cwd, cargo.POLYACT_RS_ROOT)
                    self.assertEqual(
                        command[:7],
                        [
                            "cargo",
                            "build",
                            "--locked",
                            "--target",
                            target,
                            "--profile",
                            "dev-small",
                        ],
                    )
                    names = expected
                    if "linux" in target:
                        names = ["bwrap"] if command[8] == "bwrap" else expected[:-1]
                        if names != ["bwrap"]:
                            self.assertEqual(
                                kwargs["env"]["POLYACT_BWRAP_SHA256"],
                                hashlib.sha256(b"bwrap").hexdigest(),
                            )
                    self.assertEqual(
                        command[7:], [arg for name in names for arg in ("--bin", name)]
                    )
                    output = root / "target" / target / "dev-small"
                    output.mkdir(parents=True, exist_ok=True)
                    for name in names:
                        (output / f"{name}{suffix}").write_bytes(name.encode())

                with (
                    patch.dict(os.environ, CARGO_TARGET_DIR=str(root / "target")),
                    patch.object(
                        cargo, "resolve_polyact_v8_cargo_env", return_value={}
                    ),
                    patch.object(
                        cargo.subprocess, "run", side_effect=emulate_cargo
                    ) as run,
                ):
                    package = assemble_package(args)
                self.assertEqual(run.call_count, 2 if "linux" in target else 1)
                manifest = json.loads((package / "polyact-package.json").read_bytes())
                self.assertEqual(manifest["variant"], "polyact")
                self.assertEqual(manifest["entrypoint"], f"bin/polyact{suffix}")
                self.assertEqual(manifest["target"], target)
                self.assertIn("Apache License", (package / "LICENSE").read_text())
                notice = (package / "NOTICE").read_text(encoding="utf-8")
                self.assertIn("OpenAI Codex", notice)
                self.assertIn("PolyAct modifies", notice)
                self.assertIn("the V8 project authors", notice)
                self.assertIn("Andrew Gallant", notice)
                source = package / "bwrap-source.zip"
                self.assertEqual(source.exists(), "linux" in target)
                if source.exists():
                    self.assertIn("GNU LIBRARY GENERAL PUBLIC LICENSE", notice)
                    with zipfile.ZipFile(source) as archive:
                        for name in (
                            "bwrap/src/main.rs",
                            "bwrap/build.rs",
                            "bwrap/Cargo.toml",
                            "vendor/bubblewrap/COPYING",
                            "vendor/bubblewrap/bubblewrap.c",
                            "vendor/bubblewrap/utils.c",
                            "vendor/bubblewrap/bind-mount.c",
                            "vendor/bubblewrap/network.c",
                            "Cargo.lock",
                        ):
                            self.assertEqual(
                                archive.read(name),
                                (cargo.POLYACT_RS_ROOT / name).read_bytes(),
                            )
                for name in expected:
                    folder = "polyact-resources" if name in helpers else "bin"
                    self.assertEqual(
                        (package / folder / f"{name}{suffix}").read_bytes(),
                        name.encode(),
                    )

    def test_release_rust_materials_and_bwrap_replacement(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            target = "x86_64-unknown-linux-gnu"
            package = root / "package"
            rg = root / "rg"
            rg.write_bytes(b"rg")
            rg.chmod(0o755)
            crate = root / "Cargo.toml"
            crate.write_bytes(
                b'[package]\nname = "demo"\nversion = "1.0.0"\nlicense-file = "terms.txt"'
            )
            (root / "terms.txt").write_bytes(b"demo license")
            args = create_parser().parse_args(
                [
                    "--target",
                    target,
                    "--package-dir",
                    str(package),
                    "--rg-bin",
                    str(rg),
                    "--cargo-profile",
                    "release",
                    "--strip",
                    "none",
                    "--force",
                ]
            )
            change_helper = False

            def emulate(command, *, stdout, **kwargs):
                self.assertEqual(
                    command[-1], "--message-format=json-render-diagnostics"
                )
                stdout.write(
                    json.dumps(
                        {
                            "reason": "compiler-artifact",
                            "package_id": "registry+demo",
                            "manifest_path": str(crate),
                        }
                    ).encode()
                    + b"\n"
                )
                directory = root / "target" / target / "release"
                directory.mkdir(parents=True, exist_ok=True)
                for name in command[8:-1:2]:
                    (directory / name).write_bytes(b"fixture")
                if change_helper and "polyact" in command:
                    (directory / "bwrap").write_bytes(b"modified")

            with (
                patch.dict(os.environ, CARGO_TARGET_DIR=str(root / "target")),
                patch.object(cargo, "resolve_polyact_v8_cargo_env", return_value={}),
                patch.object(cargo.subprocess, "run", side_effect=emulate),
            ):
                assemble_package(args)
                notice = (package / "NOTICE").read_text(encoding="utf-8")
                self.assertEqual(notice.count("demo license"), 1)
                self.assertNotIn(tmp, notice)
                change_helper = True
                with self.assertRaisesRegex(RuntimeError, "bwrap changed"):
                    assemble_package(args)
                self.assertEqual(
                    (package / "polyact-resources/bwrap").read_bytes(), b"fixture"
                )

    def test_wrong_prebuilt_name_fails_before_cargo_or_fetch(self) -> None:
        args = create_parser().parse_args(
            ["--target", "x86_64-unknown-linux-gnu", "--entrypoint-bin", "codex"]
        )
        with self.assertRaisesRegex(RuntimeError, "Expected --entrypoint-bin"):
            assemble_package(args)


class OutputSafetyTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.out = self.root / "out"
        self.entry = self.root / "polyact"
        self.entry.write_bytes(b"input")
        self.entry.chmod(0o755)
        self.args = create_parser().parse_args(
            [
                "--target",
                "x86_64-unknown-linux-gnu",
                "--package-dir",
                str(self.out),
                "--force",
            ]
        )
        for name in (
            "entrypoint_bin",
            "code_mode_host_bin",
            "exec_server_bin",
            "bwrap_bin",
            "rg_bin",
        ):
            setattr(self.args, name, self.entry)
        assemble_package(self.args)
        self.old = self.out / "bin/polyact"

    def test_replacement_requires_an_existing_package_and_disjoint_inputs(self):
        self.args.rg_bin = self.old
        with self.assertRaisesRegex(RuntimeError, "overlaps input"):
            assemble_package(self.args)
        self.assertEqual(self.old.read_bytes(), b"input")
        self.args.rg_bin = self.entry
        self.entry.write_bytes(b"new")
        with (
            patch(
                "polyact_package.cli.validate_package_dir",
                side_effect=RuntimeError("invalid"),
            ),
            self.assertRaisesRegex(RuntimeError, "invalid"),
        ):
            assemble_package(self.args)
        self.assertEqual(self.old.read_bytes(), b"input")
        assemble_package(self.args)
        self.assertEqual(self.old.read_bytes(), b"new")
        (self.out / "polyact-package.json").unlink()
        with self.assertRaisesRegex(RuntimeError, "non-package"):
            assemble_package(self.args)
        self.assertEqual(self.old.read_bytes(), b"new")

    def test_invalid_archives_and_failed_writes_keep_old_outputs(self):
        old = self.root / "existing.zip"
        old.write_bytes(b"existing")
        self.entry.write_bytes(b"new")
        for invalid in (self.root / "bad.ext", self.out / "nested.zip", old):
            self.args.archive_output = [old, invalid]
            with self.assertRaises(RuntimeError):
                assemble_package(self.args)
            self.assertEqual(self.old.read_bytes(), b"input")
        with (
            patch.object(
                archive, "write_zip_archive", side_effect=OSError("disk full")
            ),
            self.assertRaisesRegex(OSError, "disk full"),
        ):
            archive.write_archive(self.out, old, force=True)
        self.assertEqual(old.read_bytes(), b"existing")
        bad = self.root / "bad.ext"
        bad.write_bytes(b"existing")
        with self.assertRaisesRegex(RuntimeError, "Unsupported"):
            archive.write_archive(self.out, bad, force=True)
        self.assertEqual(bad.read_bytes(), b"existing")
        self.args.rg_bin = old
        self.args.archive_output = [old]
        with self.assertRaisesRegex(RuntimeError, "overlaps input"):
            assemble_package(self.args)

    def test_force_rejects_archive_hard_linked_to_an_input(self):
        alias = self.root / "alias.zip"
        os.link(self.entry, alias)
        self.args.archive_output = [alias]
        with self.assertRaisesRegex(RuntimeError, "overlaps input"):
            assemble_package(self.args)
        self.assertTrue(alias.samefile(self.entry))

    def test_force_never_follows_a_directory_symlink_or_junction(self):
        linked = self.root / "linked"
        if os.name == "nt":
            import _winapi

            _winapi.CreateJunction(str(self.out), str(linked))
        else:
            linked.symlink_to(self.out, target_is_directory=True)
        self.args.package_dir = linked
        with self.assertRaisesRegex(RuntimeError, "link"):
            assemble_package(self.args)
        self.args.package_dir = linked / "child"
        with self.assertRaisesRegex(RuntimeError, "link"):
            assemble_package(self.args)
        self.assertEqual(self.old.read_bytes(), b"input")

    @unittest.skipIf(os.name == "nt", "requires unprivileged symlinks")
    def test_force_never_follows_an_archive_link(self):
        linked_archive = self.root / "linked.zip"
        linked_archive.symlink_to(self.entry)
        with self.assertRaisesRegex(RuntimeError, "link"):
            archive.write_archive(self.out, linked_archive, force=True)
        self.assertEqual(self.entry.read_bytes(), b"input")
        self.assertEqual(self.old.read_bytes(), b"input")


class PackageVersionTest(unittest.TestCase):
    def test_accepts_release_prerelease_and_build_versions(self) -> None:
        for version in (
            "0.0.0",
            "1.2.3",
            "0.0.0-internal.deadbeef",
            "1.2.3-alpha.1+build.01",
            "18446744073709551615.0.0",
        ):
            with self.subTest(version=version):
                self.assertEqual(parse_package_version(version), version)

    def test_rejects_versions_the_runtime_cannot_parse(self) -> None:
        for version in (
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            "01.2.3",
            "1.02.3",
            "1.2.03",
            "1.2.3-",
            "1.2.3-alpha..1",
            "1.2.3-01",
            "1.2.3+",
            "1.2.3+build..1",
            "18446744073709551616.0.0",
        ):
            with (
                self.subTest(version=version),
                self.assertRaises(argparse.ArgumentTypeError),
            ):
                parse_package_version(version)


if __name__ == "__main__":
    unittest.main()
