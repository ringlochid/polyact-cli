"""Product test targets, release targets and hosted runner labels."""
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "scripts"), str(ROOT / "polyact-cli/scripts")]
from polyact_package.targets import TARGET_SPECS
from polyact_package.version import read_workspace_version
from build_registry import manifests

RUNNERS = {
    "linux-x64": "ubuntu-24.04",
    "linux-arm64": "ubuntu-24.04-arm",
    "darwin-x64": "macos-15-intel",
    "darwin-arm64": "macos-15",
    "win32-x64": "windows-2025",
    "win32-arm64": "windows-11-arm",
}


def triple(key, test=False):
    system, arch = key.split("-")
    suffix = {
        "linux": "unknown-linux-gnu" if test else "unknown-linux-musl",
        "darwin": "apple-darwin",
        "win32": "pc-windows-msvc",
    }[system]
    target = ("x86_64" if arch == "x64" else "aarch64") + "-" + suffix
    assert target in TARGET_SPECS
    return target


def matrix(test=False, fast=False):
    return {"include": [
        dict(key=k, runner=r, target=triple(k, test), arch=k.split("-")[1])
        for k, r in RUNNERS.items() if not fast or k == "linux-x64"
    ]}


def packages():
    base = manifests()
    cli = base["cli"]
    cli["os"] = ["linux", "darwin", "win32"]
    cli["cpu"] = ["x64", "arm64"]
    cli["optionalDependencies"] = {}
    result = {"cli": cli}
    for key in RUNNERS:
        system, arch = key.split("-")
        name = "@polyact/cli-" + key
        cli["optionalDependencies"][name] = cli["version"]
        result[key] = dict(base["win32"], name=name, os=[system], cpu=[arch],
                           description=f"Native PolyAct runtime for {system} {arch}")
    return result


if __name__ == "__main__":
    import os
    version = packages()["cli"]["version"]
    assert version == read_workspace_version()
    if os.getenv("GITHUB_REF_TYPE") == "tag" and os.getenv("GITHUB_REF_NAME") != f"v{version}":
        raise SystemExit("Tag must match package and workspace versions")
    launcher = (ROOT / "polyact-cli/bin/polyact.js").read_text(encoding="utf8")
    assert len(set(triple(k) for k in RUNNERS)) == 6
    for key in RUNNERS:
        assert f'"{triple(key)}": "@polyact/cli-{key}"' in launcher
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf8") as out:
        print("test=" + json.dumps(matrix(test=True, fast=os.getenv("GITHUB_EVENT_NAME") == "pull_request")), file=out)
        print("release=" + json.dumps(matrix()), file=out)
