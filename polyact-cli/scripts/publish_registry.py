"""Dry-run the three npm tarballs. --publish explicitly releases public packages."""

import argparse
import base64
import getpass
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.request
import warnings
from pathlib import Path

from build_registry import digest, manifests

REGISTRY = "https://registry.npmjs.org/"


class TokenNpm:
    """Keep the credential in memory and pass it only to isolated npm calls."""

    def __init__(self):
        self.token = None

    def __call__(self, command, *, cwd=None, check=True):
        if self.token is None:
            if not sys.stdin.isatty():
                raise SystemExit("Run from an interactive terminal for hidden input.")
            with warnings.catch_warnings():
                warnings.simplefilter("error", getpass.GetPassWarning)
                token = getpass.getpass("Temporary npm token (hidden): ").strip()
            if not token or any(ch.isspace() for ch in token):
                raise SystemExit("Missing or invalid npm token.")
            self.token = token

        with tempfile.TemporaryDirectory(prefix="polyact-npm-") as temp:
            root = Path(temp)
            config = root / "user.npmrc"
            config.write_text(
                "//registry.npmjs.org/:_authToken=${POLYACT_NPM_TOKEN}\n",
                encoding="ascii",
            )
            env = {
                k: v for k, v in os.environ.items()
                if k.upper() in {"PATH", "PATHEXT", "SYSTEMROOT", "COMSPEC",
                                 "WINDIR", "TEMP", "TMP", "LANG"}
            }
            env.update(
                POLYACT_NPM_TOKEN=self.token,
                NPM_CONFIG_USERCONFIG=str(config),
                NPM_CONFIG_GLOBALCONFIG=str(root / "empty.npmrc"),
                NPM_CONFIG_CACHE=str(root / "cache"),
                NPM_CONFIG_LOGS_MAX="0",
                NPM_CONFIG_BROWSER="false",
                NPM_CONFIG_UPDATE_NOTIFIER="false",
                NPM_CONFIG_IGNORE_SCRIPTS="true",
            )
            # npm only offers interactive OTP retries when stdin and stdout are TTYs.
            result = subprocess.run(
                command, cwd=root, env=env, stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
            )
            if result.returncode:
                match = re.search(rb"\bcode (E[A-Z0-9_]+)\b", result.stderr)
                code = match[1].decode() if match else f"exit {result.returncode}"
                raise SystemExit(f"npm {command[1]} failed ({code}). No interactive retry.")


def remote_integrity(name, version):
    url = REGISTRY + name.replace("/", "%2f") + "/" + version
    try:
        with urllib.request.urlopen(url, timeout=30) as response:
            return json.load(response)["dist"]["integrity"]
    except urllib.error.HTTPError as exc:
        if exc.code != 404:
            raise
        return None


def verify_upload(name, version, integrity):
    # The registry can accept large packages with HTTP 202 and index them later.
    for delay in (0, 5, 10, 15, 30, 30, *([60] * 15)):
        time.sleep(delay)
        remote = remote_integrity(name, version)
        if remote == integrity:
            print(f"Verified {name}@{version}", flush=True)
            return
        if remote is not None:
            raise ValueError(f"{name}@{version} exists with different bytes")
        print(f"Waiting for npm to index {name}@{version}", flush=True)
    raise RuntimeError(
        f"Registry has not indexed {name}@{version}. Check before retrying."
    )


def read_tags(name):
    url = REGISTRY + "-/package/" + name.replace("/", "%2f") + "/dist-tags"
    with urllib.request.urlopen(url, timeout=30) as response:
        return json.load(response)


def check_candidate_tags(name, version, integrity):
    # A first release may inherit "latest" from npm's stage placeholder.
    # Never remove a stable version or a tag pointing at another release.
    if "-" not in version:
        raise ValueError("Expected a prerelease")
    if remote_integrity(name, version) != integrity:
        raise ValueError(f"Unverified version for {name}")
    tags = read_tags(name)
    if tags.get("next") != version:
        raise ValueError(f"Expected {name}@next to point at {version}")
    if tags.get("latest") == version:
        print(f"Removing automatic latest tag from {name}@{version}", flush=True)
        subprocess.run(
            [
                shutil.which("npm"),
                "dist-tag",
                "rm",
                name,
                "latest",
                "--registry",
                REGISTRY,
            ],
            check=True,
        )


def publish(folder, live, tags_only=False, run=subprocess.run):
    packages = manifests()
    version = packages["cli"]["version"]
    tag = "next" if "-" in version else "latest"
    sums = dict(
        reversed(line.split())
        for line in (folder / "SHA256SUMS").read_text().splitlines()
    )
    queue = []
    pending = []
    for key in ("win32", "linux", "cli"):
        manifest = packages[key]
        name = manifest["name"]
        path = folder / (name[1:].replace("/", "-") + "-" + version + ".tgz")
        if digest(path) != sums[path.name]:
            raise ValueError(f"Checksum mismatch: {path}")
        with tarfile.open(path, "r|gz") as archive:
            first = archive.next()
            if (
                first.name != "package/package.json"
                or json.load(archive.extractfile(first)) != manifest
            ):
                raise ValueError(f"Unexpected manifest in {path}")
        with path.open("rb") as stream:
            data = hashlib.file_digest(stream, "sha512").digest()
        integrity = "sha512-" + base64.b64encode(data).decode()
        receipt = path.with_suffix(".accepted")
        if tags_only:
            if remote_integrity(name, version) == integrity:
                check_candidate_tags(name, version, integrity)
            else:
                print(f"Skipping unverified {name}@{version}")
            continue
        if live:
            remote = remote_integrity(name, version)
            if remote == integrity:
                print(f"{name}@{version} already verified")
                continue
            if remote is not None:
                raise ValueError(f"{name}@{version} exists with different bytes")
            if receipt.exists():
                if receipt.read_text().strip() != integrity:
                    raise ValueError(
                        f"Changed bytes since npm accepted {name}@{version}"
                    )
                print(f"npm already accepted {name}@{version}. Skipping upload.")
                pending.append((name, version, integrity))
                continue
        queue.append((name, path, integrity, receipt))

    for name, path, integrity, receipt in queue:
        # Platform uploads can index concurrently. Keep the launcher private
        # until both dependencies are downloadable with the expected bytes.
        if name == packages["cli"]["name"]:
            for record in pending:
                verify_upload(*record)
            pending.clear()
        print(f"{name}@{version} ({tag})", flush=True)
        run(
            [
                shutil.which("npm"),
                "publish",
                str(path.resolve()),
                "--ignore-scripts",
                "--registry",
                REGISTRY,
                "--access",
                "public",
                "--tag",
                tag,
                *([] if live else ["--dry-run", "--offline"]),
            ],
            cwd=folder,
            check=True,
        )
        if live:
            receipt.write_text(integrity + "\n", encoding="ascii")
            pending.append((name, version, integrity))
    for record in pending:
        verify_upload(*record)


def publish_with_token(folder):
    publish(folder, True, run=TokenNpm())
    # npm may assign latest to the first release even with --tag next.
    # Report registry state without attempting any tag mutations.
    for manifest in manifests().values():
        name = manifest["name"]
        tags = read_tags(name)
        print(f"{name}: next={tags.get('next')} latest={tags.get('latest')}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--publish", action="store_true", help="Publish publicly to npmjs.org"
    )
    mode.add_argument(
        "--next-only",
        action="store_true",
        help="Remove automatic latest tags only from verified next releases",
    )
    mode.add_argument(
        "--publish-with-token", action="store_true",
        help="Publish publicly with a hidden token prompt and report registry tags",
    )
    args = parser.parse_args()
    if args.publish_with_token:
        publish_with_token(args.folder)
    else:
        publish(args.folder, args.publish, args.next_only)
