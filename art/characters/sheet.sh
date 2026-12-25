#!/bin/bash
# sheet.sh name out [fine]: four views of a character, its tests and its .blend.
S=$(cd "$(dirname "$0")" && pwd); n=$1; O=$2
PYTHONDONTWRITEBYTECODE=1 /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup --python-exit-code 1 -P "$S/show.py" -- $n "$O" sheet ${3:-4} 2>&1 | grep -E "CHECK|Error|line [0-9]+, in"
cd "$O" && ffmpeg -v error -y -f lavfi -i color=0x2f57d8:s=2480x1160 -i $n-0.png -i $n-1.png -i $n-2.png -i $n-3.png -filter_complex "[0][1]overlay=0:0[a];[a][2]overlay=620:0[b];[b][3]overlay=1240:0[c];[c][4]overlay=1860:0" -frames:v 1 $n.png
