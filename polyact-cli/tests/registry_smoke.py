"""Test npm installs in isolation, using a loopback registry unless --online is given."""

import argparse
import base64
import hashlib
import http.server
import io
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import threading
from pathlib import Path
from urllib.parse import unquote
from urllib.request import urlopen

WIN = sys.platform == "win32"


def check_rg(launcher, root, env):
    # Keep the host's rg out of reach, then issue a real local command via
    # the app server. No model request, API token or login is required.
    path = str(Path(os.environ["SystemRoot"]) / "System32") if WIN else str(root)
    assert not shutil.which("rg", path=path)
    (root / "sample.txt").write_text("polyact-match\n")
    with subprocess.Popen(
        [shutil.which("node"), launcher, "app-server"],
        env={**env, "PATH": path},
        cwd=root,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    ) as proc:
        timer = threading.Timer(45, proc.kill)
        timer.start()
        try:

            def rpc(**body):
                proc.stdin.write(json.dumps(body) + "\n")
                proc.stdin.flush()
                if "id" in body:
                    for line in proc.stdout:
                        msg = json.loads(line)
                        if msg.get("id") == body["id"]:
                            if "error" in msg:
                                raise RuntimeError(msg["error"])
                            return msg["result"]
                    raise RuntimeError("app-server exited early")

            rpc(
                id=1,
                method="initialize",
                params={"clientInfo": {"name": "package_test", "version": "1"}},
            )
            rpc(method="initialized")
            result = rpc(
                id=2,
                method="command/exec",
                params={
                    "command": ["rg", "polyact-match", "sample.txt"],
                    "cwd": str(root),
                    "sandboxPolicy": {"type": "dangerFullAccess"},
                },
            )
            assert (
                result["exitCode"] == 0 and result["stdout"].strip() == "polyact-match"
            ), result
            print("Bundled rg search passed without system rg")
        finally:
            proc.stdin.close()
            proc.wait(timeout=50)
            timer.cancel()


def fixture(root):
    # A synthetic previous version exercises upgrade without touching a real installation.
    file = root / "previous.tgz"
    with tarfile.open(file, "w:gz") as archive:
        data = b'{"name":"@polyact/cli","version":"0.0.0-test.0"}'
        item = tarfile.TarInfo("package/package.json")
        item.size = len(data)
        archive.addfile(item, io.BytesIO(data))
    return file


def smoke(folder, root, online=False, six_platforms=False):
    metadata, files, fetched = {}, {}, set()

    class Registry(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            key = unquote(self.path.lstrip("/"))
            if key in metadata:
                data = json.dumps(metadata[key]).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
            elif key in files:
                fetched.add(key)
                self.send_response(200)
                self.send_header("Content-Length", str(files[key].stat().st_size))
                self.end_headers()
                with files[key].open("rb") as f:
                    shutil.copyfileobj(f, self.wfile)
            else:
                self.send_error(404)

    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Registry) as server:
        url = f"http://127.0.0.1:{server.server_port}/"
        for line in (folder / "SHA256SUMS").read_text().splitlines():
            checksum, filename = line.split()
            path = folder / filename
            with path.open("rb") as f:
                assert hashlib.file_digest(f, "sha256").hexdigest() == checksum
            with tarfile.open(path, "r|gz") as t:
                first = t.next()
                assert first.name == "package/package.json"
                pkg = json.load(t.extractfile(first))
            name, version = pkg["name"], pkg["version"]
            tag = "next" if "-" in version else "latest"
            if online:
                endpoint = "https://registry.npmjs.org/" + name.replace("/", "%2f")
                with urlopen(endpoint, timeout=30) as response:
                    remote = json.load(response)
                assert remote["dist-tags"][tag] == version, name
                with path.open("rb") as f:
                    data = hashlib.file_digest(f, "sha512").digest()
                integrity = "sha512-" + base64.b64encode(data).decode()
                assert remote["versions"][version]["dist"]["integrity"] == integrity, (
                    name
                )
                print("Verified registry tag and integrity", name, version)
            with path.open("rb") as f:
                sha = hashlib.file_digest(f, "sha1").hexdigest()
            pkg["dist"] = {"shasum": sha, "tarball": url + filename}
            metadata[name] = {
                "name": name,
                "dist-tags": {tag: version},
                "versions": {version: pkg},
            }
            files[filename] = path
        entry = metadata["@polyact/cli"]["versions"][version]
        deps = entry["optionalDependencies"]
        platforms = {"win32-x64", "linux-x64"}
        if six_platforms:
            platforms |= {"win32-arm64", "linux-arm64", "darwin-x64", "darwin-arm64"}
        assert set(deps) == {f"@polyact/cli-{item}" for item in platforms}
        assert set(metadata) == {"@polyact/cli", *deps}
        assert all(pin == version for pin in deps.values())
        arch = subprocess.check_output(
            [shutil.which("node"), "-p", "process.arch"], text=True
        ).strip()
        selected = f"@polyact/cli-{sys.platform}-{arch}"
        assert selected in deps
        runtime = metadata[selected]["versions"][version]
        assert runtime["os"] == [sys.platform] and runtime["cpu"] == [arch]
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            prefix = root / "prefix"
            config = root / "empty.npmrc"
            config.touch()
            home = root / "home"
            home.mkdir()
            env = {
                k: v
                for k, v in os.environ.items()
                if k.upper()
                in {
                    "PATH",
                    "SYSTEMROOT",
                    "COMSPEC",
                    "PATHEXT",
                    "TEMP",
                    "TMP",
                    "WINDIR",
                    "LANG",
                }
            }
            env.update(
                HOME=str(home),
                USERPROFILE=str(home),
                POLYACT_HOME=str(home),
                CODEX_HOME=str(home),
                NPM_CONFIG_USERCONFIG=str(config),
                NPM_CONFIG_CACHE=str(root / "cache"),
                NPM_CONFIG_UPDATE_NOTIFIER="false",
                NO_PROXY="127.0.0.1",
            )

            def npm(action, target):
                subprocess.run(
                    [
                        shutil.which("npm.cmd" if WIN else "npm"),
                        action,
                        "-g",
                        "--prefix",
                        prefix,
                        "--registry",
                        "https://registry.npmjs.org/" if online else url,
                        "--no-audit",
                        "--no-fund",
                        "--fetch-retries=0",
                        target,
                    ],
                    env=env,
                    cwd=root,
                    check=True,
                    timeout=600 if online else 300,
                )

            npm("install", f"@polyact/cli@{tag}")
            modules = (prefix if WIN else prefix / "lib") / "node_modules"
            cli = modules / "@polyact/cli"
            bin_dir = prefix if WIN else prefix / "bin"
            commands = [
                bin_dir / (n + (".cmd" if WIN else "")) for n in ("pa", "polyact")
            ]
            for cmd in commands:
                output = subprocess.check_output(
                    [cmd, "--version"], cwd=root, env=env, text=True
                )
                print(cmd.name, output.strip())
                assert version in output
            if not online:
                assert len(fetched) == 2 and any(
                    f"{sys.platform}-{arch}-" in f for f in fetched
                ), fetched
            models = subprocess.check_output(
                [commands[0], "pi", "list"], cwd=root, env=env
            )
            print("Pi models:", len(models.splitlines()))
            assert len(models.splitlines()) > 1000
            check_rg(cli / "bin/polyact.js", root, env)
            npm("uninstall", "@polyact/cli")
            assert not cli.exists() and not any(cmd.exists() for cmd in commands)
            npm("install", fixture(root))
            assert (
                json.loads((cli / "package.json").read_bytes())["version"]
                == "0.0.0-test.0"
            )
            npm("install", f"@polyact/cli@{tag}")
            assert version in subprocess.check_output(
                [commands[0], "--version"], cwd=root, env=env, text=True
            )
            npm("uninstall", "@polyact/cli")
            assert not cli.exists() and not any(cmd.exists() for cmd in commands)
            print("Install, fixture upgrade and uninstall passed", sys.platform)
        finally:
            server.shutdown()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument(
        "--online", action="store_true", help="Verify and install from npmjs.org"
    )
    parser.add_argument(
        "--six-platforms", action="store_true", help="Require all six native packages"
    )
    args = parser.parse_args()
    # The native CLI refuses to create helper aliases under the system temp path.
    with tempfile.TemporaryDirectory(
        dir=Path.home(), prefix=".polyact-npm-test-"
    ) as tmp:
        smoke(args.folder.resolve(), Path(tmp), args.online, args.six_platforms)
