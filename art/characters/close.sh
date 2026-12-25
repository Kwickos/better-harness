#!/bin/bash
# close.sh name out "rows" [fine]: the close-ups listed in CLOSE, one row each.
S=$(cd "$(dirname "$0")" && pwd); n=$1; O=$2; I=""
for r in $3; do PYTHONDONTWRITEBYTECODE=1 /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup --python-exit-code 1 -P "$S/show.py" -- $n "$O" $r ${4:-4} 2>&1 | grep -E "Error|line [0-9]+, in" & done; wait
cd "$O"
for r in $3; do ffmpeg -v error -y -f lavfi -i color=0x2f57d8:s=2100x420 -i $n-c${r}0.png -i $n-c${r}1.png -i $n-c${r}2.png -i $n-c${r}3.png -i $n-c${r}4.png -filter_complex "[1][2][3][4][5]hstack=5[a];[0][a]overlay" -frames:v 1 $n-row$r.png; I="$I -i $n-row$r.png"; done
ffmpeg -v error -y $I -filter_complex "vstack=$(echo $3 | wc -w | tr -d ' ')" -frames:v 1 $n-close.png
