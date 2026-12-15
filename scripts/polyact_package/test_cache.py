"""Concurrent cache publication verified entirely against synthetic inputs."""

from concurrent.futures import ThreadPoolExecutor
import gzip
import hashlib
from pathlib import Path
import sys
import tempfile
from threading import Barrier
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from polyact_package import dotslash, v8
from polyact_package.targets import TARGET_SPECS


class CacheTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_parallel_ripgrep_fetch_and_cache_hit(self):
        payload = gzip.compress(b"verified executable")
        artifact = dotslash.DotSlashArtifact(
            len(payload), hashlib.sha256(payload).hexdigest(), "gz", "rg", "example.gz"
        )
        barrier = Barrier(2, timeout=10)

        def download(url, candidate):
            candidate.write_bytes(payload)
            barrier.wait()

        def fetch():
            return dotslash.fetch_dotslash_executable(
                TARGET_SPECS["x86_64-unknown-linux-gnu"],
                manifest_path=self.root / "manifest",
                artifact_label="ripgrep",
                cache_key="test-rg",
                dest_name="rg",
            )

        with (
            patch.object(dotslash, "artifact_for_target", return_value=artifact),
            patch.object(dotslash, "default_cache_root", return_value=self.root),
            patch.object(
                dotslash, "download_archive", side_effect=download
            ) as downloads,
            ThreadPoolExecutor(max_workers=2) as pool,
        ):
            first, second = [pool.submit(fetch) for _ in range(2)]
            result = first.result()
            self.assertEqual(result, second.result())
            self.assertEqual(result.read_bytes(), b"verified executable")
            self.assertEqual(
                len({call.args[1] for call in downloads.call_args_list}), 2
            )
            with patch.object(
                Path, "replace", side_effect=AssertionError("cache hit rewritten")
            ):
                self.assertEqual(fetch(), result)
            self.assertEqual(downloads.call_count, 2)
            self.assertEqual(list(result.parent.glob(".fetch-*")), [])

    def test_bad_v8_download_never_removes_another_builders_valid_entry(self):
        dest = self.root / "v8.gz"
        expected = hashlib.sha256(b"valid").hexdigest()

        def download(url, candidate):
            candidate.write_bytes(b"invalid")
            dest.write_bytes(b"valid")

        with patch.object(v8, "download_file", side_effect=download):
            with self.assertRaisesRegex(RuntimeError, "checksum"):
                v8.ensure_valid_artifact(dest, expected, "unused")
        self.assertEqual(dest.read_bytes(), b"valid")
        self.assertEqual(list(self.root.glob(".fetch-*")), [])
