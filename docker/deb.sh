#!/usr/bin/env bash
# Package this repository's Linux window (`linux/`) as a .deb, in dist/:
#   docker/deb.sh             in UUOB's repository
#   uuob/docker/deb.sh        in an app's repository (UUOB's is its `uuob` folder)
# It needs Ubuntu 24.04, Debian 13 or newer, Intel/AMD (docker/deb.Dockerfile).
#
# Any app is packaged the same way, from what its repository says:
#   linux/<id>.desktop        its entry in the system's menu; <id> is its GTK application id
#   linux/Cargo.toml          the program; [package.metadata.deb] `recommends`, if it needs more
#   linux/<id>.svg            its icon, or the one of its other builds (app/src-tauri/icons/icon.svg)
# UUOB_DEB_JOBS: how many processor cores to build with (all by default).
set -euo pipefail

if [ -z "${UUOB_IN_DEB:-}" ]; then
  HERE="$(cd "$(dirname "$0")" && pwd)"
  ROOT="$(git -C "$HERE" rev-parse --show-superproject-working-tree)"
  ROOT="${UUOB_ROOT:-${ROOT:-$(git -C "$HERE" rev-parse --show-toplevel)}}"
  IMAGE=uuob-deb:1
  docker image inspect "$IMAGE" >/dev/null 2>&1 || docker build -t "$IMAGE" -f "$HERE/deb.Dockerfile" "$HERE"
  exec docker run --rm -i --network host -v "$ROOT":/work -w /work -v "$HERE/deb.sh":/deb.sh:ro \
    -v uuob-cargo-registry:/usr/local/cargo/registry -v "uuob-target-deb-$(basename "$ROOT")":/work/target \
    -e CARGO_TERM_COLOR=never -e UUOB_IN_DEB=1 -e UUOB_DEB_JOBS -e OWNER="$(id -u):$(id -g)" "$IMAGE" bash /deb.sh
fi

# --- in the container ---
vfile=Cargo.toml; [ -f crates/uuob-app/Cargo.toml ] && vfile=crates/uuob-app/Cargo.toml
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$vfile" | head -1)
crate=$(sed -n 's/^name = "\(.*\)"/\1/p' linux/Cargo.toml | head -1)   # [package] comes first,
program=$(sed -n 's/^name = "\(.*\)"/\1/p' linux/Cargo.toml | sed -n 2p) # then [[bin]]
recommends=$(sed -n '/^\[package.metadata.deb\]/,/^\[/s/^recommends = "\(.*\)"/\1/p' linux/Cargo.toml)
desktop=$(ls linux/*.desktop); name=$(sed -n 's/^Name=//p' "$desktop"); id=$(basename "$desktop" .desktop)
icon=linux/$id.svg; [ -f "$icon" ] || icon=app/src-tauri/icons/icon.svg
app=$(echo "$name" | tr '[:upper:]' '[:lower:]')
package=uuob; [ "$app" = uuob ] || package=uuob-$app # as its Homebrew cask is called
arch=$(dpkg --print-architecture)
summary=$(sed -n 's/^Comment=//p' "$desktop")
for v in name version crate program id summary; do [ -n "${!v}" ] || { echo "No $v found for the package." >&2; exit 1; }; done
[ -f "$icon" ] || { echo "No icon: add linux/$id.svg." >&2; exit 1; }
desktop-file-validate "$desktop"

CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --release --locked -p "$crate" ${UUOB_DEB_JOBS:+-j "$UUOB_DEB_JOBS"}

W=$(mktemp -d) && P=$W/debian/$package
install -Dm755 "target/release/$program" "$P/usr/bin/$program"
install -Dm644 "$desktop" "$P/usr/share/applications/$id.desktop"
install -Dm644 "$icon" "$P/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 LICENSE "$P/usr/share/doc/$package/copyright"
# The system libraries it needs, and from which version on, read from the program itself.
printf 'Source: %s\n\nPackage: %s\nArchitecture: any\n' "$package" "$package" > "$W/debian/control"
depends=$(cd "$W" && dpkg-shlibdeps -O "debian/$package/usr/bin/$program" | sed -n 's/^shlibs:Depends=//p')
[ -n "$depends" ] || { echo "Could not read what $program needs." >&2; exit 1; }
mkdir -p "$P/DEBIAN" dist
{
  echo "Package: $package"
  echo "Version: $version"
  echo "Architecture: $arch"
  echo "Maintainer: UUOB <noreply@github.com>"
  echo "Homepage: https://github.com/UUOB"
  echo "Section: utils"
  echo "Priority: optional"
  echo "Installed-Size: $(du -sk "$P/usr" | cut -f1)"
  echo "Depends: $depends"
  [ -z "$recommends" ] || echo "Recommends: $recommends"
  echo "Description: $summary"
} > "$P/DEBIAN/control"
chmod -R u+rwX,go+rX,go-w "$P"
out=dist/$name-$version-$arch.deb
dpkg-deb --root-owner-group -Zxz --build "$P" "$out"
chown "$OWNER" dist "$out"
