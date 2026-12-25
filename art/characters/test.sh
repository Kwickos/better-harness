#!/bin/sh
# test.sh ["names"] [actions]: does anything go through anything while they move?
here=$(cd "$(dirname "$0")" && pwd); logs=$(mktemp -d); export PYTHONDONTWRITEBYTECODE=1
for n in ${1:-fox cat bunny dog hedgehog}; do /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup --python-exit-code 1 -P "$here/play.py" -- $n . test $2 > "$logs/$n.log" 2>&1 & done; wait
grep -hE "CHECK|Error|line " "$logs"/*.log | grep -v "CHECK ear" | sed 's/^CHECK //'
