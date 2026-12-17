#!/bin/sh
# Native PolyAct installer for Linux and macOS. Run in a subshell, including when piped.
(
set -eu
umask 077
fail() { printf '%s\n' "$*" >&2; exit 1; }
version=0.177.6
case "$(uname -s) $(uname -m)" in
    'Linux x86_64') target=x86_64-unknown-linux-musl; digest=65fd771e8e9b4cbd6337314c80f4b2ffb81490a0cddf30060bd8f7600c4121f0 ;;
    'Linux aarch64'|'Linux arm64') target=aarch64-unknown-linux-musl; digest=84507daf384e7e221e3091d4decc182249cc342900c9380873021f4af412faa7 ;;
    'Darwin x86_64') target=x86_64-apple-darwin; digest=62871190c7ba14cf7ab48949b7f754e8088e27564f6ffd76453ec6d8b859e36b ;;
    'Darwin arm64') target=aarch64-apple-darwin; digest=971888138222e18e10147f46f17132003d13ad475ed1ab96f5246097ef1dd716 ;;
    *) fail 'Expected Linux or macOS on x64 or ARM64.' ;;
esac
for tool in curl tar cmp mktemp readlink find wc; do
    command -v "$tool" >/dev/null || fail "Missing $tool"
done
url="https://github.com/ringlochid/polyact-cli/releases/download/v$version/polyact-$target.tar.gz"
root="$HOME/.local/share/polyact-native"
dest="$root/$version"
mkdir -p "$root"
[ ! -L "$root" ] || fail "Refusing symlink at $root"
tmp=$(mktemp -d "$root/.download.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
curl -q -fsSL --proto '=https' --proto-redir '=https' --retry 2 "$url" -o "$tmp/release.tgz"
if command -v sha256sum >/dev/null; then
    actual=$(sha256sum < "$tmp/release.tgz")
elif command -v shasum >/dev/null; then
    actual=$(shasum -a 256 < "$tmp/release.tgz")
else
    fail 'Missing sha256sum or shasum.'
fi
[ "${actual%% *}" = "$digest" ] || fail 'Release SHA-256 mismatch.'
mkdir "$tmp/native"
executables='bin/polyact bin/polyact-exec-server bin/polyact-code-mode-host polyact-path/rg'
materials='polyact-package.json NOTICE LICENSE'
case "$target" in
    *-linux-musl) executables="$executables polyact-resources/bwrap"; materials="$materials bwrap-source.zip" ;;
esac
# All archive member names are constants. The archive is pinned above.
set -- $executables $materials
tar -xzf "$tmp/release.tgz" -C "$tmp/native" "$@"
cd "$tmp/native"
mkdir -p polyact-resources
for file do
    [ -s "$file" ] && [ -f "$file" ] && [ ! -L "$file" ] || fail "Missing $file"
done
for file in $executables; do
    chmod 755 "$file"
done
ln -s polyact bin/pa
./bin/pa --version
./polyact-path/rg --version >/dev/null
cd "$root"
# Serialize activation across shells. BSD mv lacks GNU's -T option.
lock="$root/.install-$version.lock"
mkdir "$lock" || fail "Installation lock exists at $lock"
trap 'rmdir "$lock" || true; rm -rf -- "$tmp"' EXIT
if [ -e "$dest" ] || [ -L "$dest" ]; then
    for dir in "$dest" "$dest/bin" "$dest/polyact-path" "$dest/polyact-resources"; do
        [ -d "$dir" ] && [ ! -L "$dir" ] || fail "Unexpected directory $dir"
    done
    [ -L "$dest/bin/pa" ] && [ "$(readlink "$dest/bin/pa")" = polyact ] || fail 'Unexpected pa launcher.'
    for file do
        [ -f "$dest/$file" ] && [ ! -L "$dest/$file" ] && cmp -s "$tmp/native/$file" "$dest/$file" || fail "Existing files differ in $dest"
    done
    [ "$(find "$dest" ! -type d -print | wc -l)" -eq "$(($# + 1))" ] || fail "Extra files in $dest"
else
    mv "$tmp/native" "$dest"
fi
rmdir "$lock"
trap 'rm -rf -- "$tmp"' EXIT

# A child shell cannot export PATH into the shell that launched curl.
line='export PATH="$HOME/.local/share/polyact-native/'"$version"'/bin:$PATH"'
add_path() {
    profile=$1
    if [ -L "$profile" ] || { [ -e "$profile" ] && [ ! -f "$profile" ]; }; then
        printf 'Skipped %s. Add %s to PATH manually.\n' "$profile" "$dest/bin" >&2
        return
    fi
    if ! grep -Fqx "$line" "$profile" 2>/dev/null; then
        printf '\n# PolyAct CLI\n%s\n' "$line" >> "$profile"
    fi
}
if [ "${POLYACT_NO_MODIFY_PATH:-0}" != 1 ]; then
    case "${SHELL:-sh}" in
        */zsh) add_path "${ZDOTDIR:-$HOME}/.zshrc" ;;
        */fish)
            line='fish_add_path "$HOME/.local/share/polyact-native/'"$version"'/bin"'
            config="${XDG_CONFIG_HOME:-$HOME/.config}/fish"
            mkdir -p "$config"
            add_path "$config/config.fish" ;;
        */bash)
            add_path "$HOME/.bashrc"
            for name in .bash_profile .bash_login .profile; do
                if [ -f "$HOME/$name" ] || [ "$name" = .profile ]; then
                    add_path "$HOME/$name"
                    break
                fi
            done ;;
        *) add_path "$HOME/.profile" ;;
    esac
fi
printf 'Installed in %s/bin. Open a new terminal or run:\n%s\n' "$dest" "$line"
)
