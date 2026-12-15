#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
app="$root/target/release/Pad.app"
contents="$app/Contents"
icon_png="$root/resources/pad-app-icon.png"
icon_assets=$(mktemp -d "$root/target/release/PadIcon.XXXXXX")
trap 'rm -rf "$icon_assets"' EXIT HUP INT TERM

mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$root/target/release/pad" "$contents/MacOS/Pad"
cp "$root/Info.plist" "$contents/Info.plist"
cp "$root/resources/IBMPlexMono-Regular.ttf" "$contents/Resources/IBMPlexMono-Regular.ttf"
cp "$root/resources/IBMPlexMono-Italic.ttf" "$contents/Resources/IBMPlexMono-Italic.ttf"
cp "$root/resources/IBMPlexMono-Bold.ttf" "$contents/Resources/IBMPlexMono-Bold.ttf"
cp "$root/resources/IBMPlexMono-BoldItalic.ttf" "$contents/Resources/IBMPlexMono-BoldItalic.ttf"
cp "$root/resources/IBMPlexMono-LICENSE.txt" "$contents/Resources/IBMPlexMono-LICENSE.txt"
cp "$root/LICENSE" "$contents/Resources/Pad-LICENSE.txt"

for size in 16 32 64 128 256 512; do
	sips -s format png -z "$size" "$size" "$icon_png" --out "$icon_assets/icon_${size}.png" >/dev/null
done

rustc --edition=2021 "$root/tools/build_icns.rs" -o "$icon_assets/build-icns"
"$icon_assets/build-icns" "$contents/Resources/Pad.icns" \
	icp4 "$icon_assets/icon_16.png" \
	ic11 "$icon_assets/icon_32.png" \
	icp5 "$icon_assets/icon_32.png" \
	ic12 "$icon_assets/icon_64.png" \
	ic07 "$icon_assets/icon_128.png" \
	ic13 "$icon_assets/icon_256.png" \
	ic08 "$icon_assets/icon_256.png" \
	ic14 "$icon_assets/icon_512.png" \
	ic09 "$icon_assets/icon_512.png" \
	ic10 "$icon_png"
printf '%s\n' "$app"
