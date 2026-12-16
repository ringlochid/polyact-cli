#!/bin/sh
# Native PolyAct installer for Linux x64. Run in a subshell, including when piped.
(
set -eu
umask 077
fail() { printf '%s\n' "$*" >&2; exit 1; }
[ "$(uname -sm)" = "Linux x86_64" ] || fail 'Expected Linux x64 with glibc 2.39+ and OpenSSL 3.'
for tool in curl tar sha256sum mktemp; do
    command -v "$tool" >/dev/null || fail "Missing $tool"
done

version=0.177.5
target=x86_64-unknown-linux-gnu
digest=ec5e843539521cdd32b08ab45b227d2a33ce7e6c8a8bc4c76c2e80c5a03241c0
url="https://github.com/ringlochid/polyact-cli/releases/download/v$version/polyact-$version-$target-pi.tgz"
root="$HOME/.local/share/polyact-native"
dest="$root/$version"
mkdir -p "$root"
[ ! -L "$root" ] || fail "Refusing symlink at $root"
tmp=$(mktemp -d "$root/.download.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
curl -q -fsSL --proto '=https' --proto-redir '=https' --retry 2 "$url" -o "$tmp/release.tgz"
actual=$(sha256sum < "$tmp/release.tgz")
[ "${actual%% *}" = "$digest" ] || fail 'Release SHA-256 mismatch.'
mkdir "$tmp/native"
pkg="package/vendor/$target"
tar -xzf "$tmp/release.tgz" -C "$tmp/native" --strip-components=3 --no-same-owner \
    "$pkg/bin/polyact" "$pkg/bin/polyact-exec-server" "$pkg/bin/polyact-code-mode-host" \
    "$pkg/polyact-path/rg" "$pkg/polyact-resources/bwrap" "$pkg/polyact-package.json" \
    "$pkg/NOTICE" "$pkg/LICENSE" "$pkg/bwrap-source.zip"
cd "$tmp/native"
for file in bin/polyact bin/polyact-exec-server bin/polyact-code-mode-host polyact-path/rg polyact-resources/bwrap; do
    [ -f "$file" ] && [ ! -L "$file" ] || fail "Missing $file"
    chmod 755 "$file"
done
[ -s polyact-package.json ] && [ -s NOTICE ] && [ -s LICENSE ] && [ -s bwrap-source.zip ] || fail 'Incomplete archive.'
ln -s polyact bin/pa
./bin/pa --version
./polyact-path/rg --version >/dev/null
cd "$root"
if [ -e "$dest" ] || [ -L "$dest" ]; then
    [ -d "$dest" ] && [ ! -L "$dest" ] && diff --no-dereference -qr "$tmp/native" "$dest" >/dev/null || fail "Existing files differ in $dest"
else
    mv -Tn "$tmp/native" "$dest"
    [ ! -e "$tmp/native" ] || fail 'Another installation is in progress.'
fi

# A child shell cannot export PATH into the shell that launched curl.
line='export PATH="$HOME/.local/share/polyact-native/0.177.5/bin:$PATH"'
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
            line='fish_add_path "$HOME/.local/share/polyact-native/0.177.5/bin"'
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
