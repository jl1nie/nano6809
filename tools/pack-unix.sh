#!/bin/sh
# FUZIX, the bitstream, the manuals and their licences into the archives of
# the programs for macOS and Linux, as the Windows zip has them:
#   tools/pack-unix.sh DIR
# DIR has the files of tools/make-release.sh and tn20k-*.tar.gz of
# .github/workflows/programs.yml; SHA256SUMS there is made anew.
set -eu
cd "$1"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
unzip -q tn20k-*-windows-x64.zip -d "$T"
W=$(echo "$T"/tn20k-*-windows-x64)
for a in tn20k-macos-arm64 tn20k-linux-x64; do
	tar xzf $a.tar.gz -C "$T"
	N=$T/$a
	cp "$W"/*.img "$W"/*.fs "$W"/manual*.md "$N/"
	cp "$W"/LICENSES/FUZIX-*.txt "$N/LICENSES/"
	cp -r "$W/LICENSES/camelforth-6809" "$N/LICENSES/"
	tr -d '\r' < "$W/LICENSES/README.txt" > "$N/LICENSES/README.txt"
	[ -x "$N/tn20k" ] && [ -x "$N/tn20k-gui" ]
	tar czf $a.tar.gz -C "$T" $a
done
if command -v sha256sum > /dev/null; then S=sha256sum; else S="shasum -a 256"; fi
$S *.zip *.gz *.fs > SHA256SUMS
cat SHA256SUMS
