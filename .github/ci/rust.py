"""Use the locked Rust package and prebuilt V8 without Chromium submodules."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

from platforms import ROOT, TARGET_SPECS
from polyact_package.v8 import resolve_polyact_v8_cargo_env

RS = ROOT / "polyact-rs"


def run(*argv, cwd=RS):
    print("+", *argv, flush=True)
    subprocess.run(argv, cwd=cwd, check=True)


def vendor_v8():
    lock = tomllib.loads((RS / "Cargo.lock").read_text(encoding="utf8"))
    source, = [p["source"] for p in lock["package"] if p["name"] == "v8"]
    url, rev = source.removeprefix("git+").split("?rev=")
    rev, commit = rev.split("#")
    assert rev == commit and len(rev) == 40 and url == "https://github.com/openai-oss-forks/rusty_v8.git"
    vendor = Path(os.environ["RUNNER_TEMP"]) / "polyact-locked-v8"
    folder = vendor / "v8"
    folder.mkdir(parents=True)
    run("git", "init", "-q", cwd=folder)
    run("git", "fetch", "--no-tags", "--depth=1", url, rev, cwd=folder)
    run("git", "-c", "core.autocrlf=false", "checkout", "--detach", rev, cwd=folder)
    assert subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=folder, text=True).strip() == rev
    (folder / ".cargo-checksum.json").write_text('{"files":{},"package":null}')
    # Cargo directory replacement preserves the exact git source ID in Cargo.lock.
    with (RS / ".cargo/config.toml").open("a", encoding="utf8") as f:
        f.write(f"""
[source.polyact-v8]
git = "{url}"
rev = "{rev}"
replace-with = "ci-vendor"
[source.ci-vendor]
directory = {json.dumps(str(vendor))}
""")


def configure(target):
    spec = TARGET_SPECS[target]
    pin = tomllib.loads((RS / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
    run("rustup", "set", "default-host", target.replace("-musl", "-gnu"))
    run("rustup", "toolchain", "install", pin, "--profile", "minimal", "--target", target,
        "--component", "rustfmt")
    host = subprocess.check_output(["rustc", "-vV"], cwd=RS, text=True)
    assert "host: " + target.replace("-musl", "-gnu") in host, host
    vendor_v8()
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf8") as f:
        for name, value in resolve_polyact_v8_cargo_env(spec).items():
            print(f"{name}={value}", file=f)


def test():
    cargo = ("cargo", "test", "--locked")
    resume = os.environ.get("RESUME_REGRESSIONS") == "true"
    if not resume:
        run(*cargo, "-p", "polyact-git-utils", "-p", "polyact-worktree",
            "--features", "futures/std,futures/async-await", "--lib", "--test", "settings", "--test", "worktree")
    if not (resume and sys.platform == "linux"):
        run(*cargo, "-p", "polyact-core", "--lib", "--", "polyact::", "polyact_")
        run(*cargo, "-p", "polyact-tui", "--lib", "--", "polyact_", "polyact::", "ctrl_c",
            "activation_key_guard", "pets::picker::tests")
        if os.environ["GITHUB_EVENT_NAME"] != "pull_request":
            run(*cargo, "-p", "polyact-aws-auth", "-p", "polyact-rmcp-client", "--lib")
            run(*cargo, "-p", "polyact-rmcp-client", "--test", "mcp_2026_message_limits",
                "--test", "mcp_2026_oauth_discovery", "--test", "streamable_http_oauth_startup",
                "--test", "streamable_http_oauth_store_pinning", "--test", "streamable_http_oauth_tool_call")
    if os.environ["GITHUB_EVENT_NAME"] != "pull_request":
        # Pi's signed tool-call fixtures execute JavaScript in the sibling Rust host.
        run("cargo", "build", "--locked", "--bin", "polyact-exec", "--bin", "polyact-code-mode-host")
        exe = RS / "target/debug" / ("polyact-exec.exe" if os.name == "nt" else "polyact-exec")
        os.environ["POLYACT_PI_TEST_EXEC"] = str(exe)
        run("node", "--test", "polyact-cli/pi/test/bridge.test.mjs", cwd=ROOT)


if __name__ == "__main__":
    if len(sys.argv) == 2:
        configure(sys.argv[1])
    else:
        # Avoid macOS /var symlinks and Windows short names in process fixtures.
        # The production checks require a stable absolute path for saved outputs.
        with tempfile.TemporaryDirectory(prefix="pa-", dir=Path.home().resolve()) as folder:
            path = str(Path(folder).resolve(strict=True))
            os.environ.update(TMPDIR=path, TEMP=path, TMP=path)
            test()
