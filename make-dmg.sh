#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
version=$(awk -F '"' '/^version = / { print $2; exit }' "$root/Cargo.toml")
app="$root/target/release/Pad.app"
dist="$root/dist"
dmg="$dist/Pad-$version.dmg"
stage=$(mktemp -d "${TMPDIR:-/tmp}/Pad-DMG.XXXXXX")
trap 'rm -rf "$stage"' EXIT HUP INT TERM

if [ -e "$dmg" ]; then
	echo "Refusing to overwrite existing disk image: $dmg" >&2
	exit 1
fi

"$root/build.sh" build --release
"$root/package.sh"
mkdir -p "$dist"
ditto "$app" "$stage/Pad.app"
ln -s /Applications "$stage/Applications"
hdiutil create -volname "Pad $version" -srcfolder "$stage" -format UDZO "$dmg"

printf 'Created %s\n' "$dmg"
