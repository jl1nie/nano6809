#!/bin/sh
# turboku-dsk.sh [TURBOKU]: host/nitros9/turboku.dsk, which tn20k-gui puts on the
# NitrOS-9 disks that it makes: the ku compiler, TurboKu, two games and the
# examples. TURBOKU: a clone of https://github.com/jl1nie/turboku, whose commit
# must be pushed. After a change there run this, and commit the disk.
set -eu
cd "$(dirname "$0")/.."
T=$(cd "${1:-../turboku}" && pwd)
[ -z "$(git -C "$T" status --porcelain)" ] && [ -n "$(git -C "$T" branch -r --contains HEAD)" ] || { echo "commit and push $T first: the disk names its source" >&2; exit 1; }
w=$(mktemp -d)
trap 'rm -rf "$w"' EXIT
# in a clone, so that nothing changes there
git clone -q "$T" "$w/t"
(
	cd "$w/t"
	cargo build --release --locked
	ku=$PWD/target/release/ku
	mkdir -p "$w/disk/LIB"
	sh demo/self.sh "$w/disk/LIB/ku"
	"$ku" os9 "$w/disk/CMDS"
	# ku puts this one in front of the programs that it makes
	cp "$w/disk/CMDS/kur" "$w/disk/LIB/ku/kur"
	mkdir "$w/games"
	cp -r "$w/disk/LIB/ku" "$w/games/kit" # it wants a short path
	for g in reversi chip8; do
		cp examples/$g.ku "$w/games/"
		(cd "$w/games" && "$ku" run --max 20000000000 kit/ku -- -O2 -L kit -o $g $g.ku) > "$w/said" 2>&1 || { cat "$w/said" >&2; exit 1; }
		cp "$w/games/$g" "$w/disk/CMDS/"
	done
	cp -r examples "$w/disk/EXAMPLES"
	cp LICENSE "$w/disk/LIB/ku/license.md"
)
(cd host && cargo run -q --release --example pack -- "$w/disk" "$(git -C "$T" log -1 --format=%cs)" nitros9/turboku.dsk)
git -C "$T" rev-parse HEAD > host/nitros9/turboku.commit
cp "$T/LICENSE" host/nitros9/turboku.LICENSE
