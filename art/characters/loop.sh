#!/bin/sh
# loop.sh out action angle [fine]: the five side by side, as a looping picture (idle -30, walk -65, work -50, wave -20)
here=$(cd "$(dirname "$0")" && pwd); names="fox cat bunny dog hedgehog"; mkdir -p "$1/$2"; base=$(cd "$1" && pwd); out=$base/$2
export PYTHONDONTWRITEBYTECODE=1
for n in $names; do /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup --python-exit-code 1 -P "$here/play.py" -- $n "$out" shots $2 $3 0:: ${4:-3} > "$out/$n.log" 2>&1 & done; wait
grep -hE "Error|line " "$out"/*.log
set -- "$2" "$base/$2.gif"
in=""; cd "$out" && for n in $names; do in="$in -framerate 25 -i $n-$1-%03d.png"; done
ffmpeg -v error -y $in -filter_complex "[0][1][2][3][4]hstack=5[g];color=0x2f57d8:s=1650x580:r=25[b];[b][g]overlay=shortest=1,format=rgb24,split[x][y];[x]palettegen=max_colors=255:reserve_transparent=0[p];[y][p]paletteuse=dither=none" -loop 0 "$2"
