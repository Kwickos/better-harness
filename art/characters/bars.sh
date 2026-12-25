#!/bin/sh
# bars.sh out ["names"] [clips] [fine] : every picture of the clips over the bar, with a clear background
cd "$(dirname "$0")"; o=$1; mkdir -p "$o" logs
for n in ${2:-fox cat bunny dog hedgehog}; do PYTHONDONTWRITEBYTECODE=1 nice "${BLENDER:-/Applications/Blender.app/Contents/MacOS/Blender}" -b --factory-startup --python-exit-code 1 -P play.py -- $n "$o" shots ${3:-bar} 0 0:: ${4:-3} > logs/br-$n.log 2>&1 & done; wait
grep -hE "CHECK faces|Error|line " logs/br-*.log; for n in ${2:-fox cat bunny dog hedgehog}; do echo "$n $(ls "$o" | grep -c "^$n-")"; done
