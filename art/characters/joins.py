"""Do the clips over the bar follow each other? The step from the last picture of one to the first of the next."""
import importlib, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wear import *
from rig import Rig
from bar import CLIPS, bar, laptop
from through import moved, points

s = scene(100, 100)
name = sys.argv[sys.argv.index("--") + 1]
col = bpy.data.collections.new(name); s.collection.children.link(col)
c = importlib.import_module(name).build(col); c.reset(); rig = Rig(c); bar(rig); laptop(rig)
seen = lambda pts: {n: [p for p in v] for n, v in pts.items() if n not in ("tail", "bar") and not n.startswith("shoe")}
def at(clip, f):
    count, pose = CLIPS[clip]
    p = pose(rig, f / count); rig.apply(p)
    hide = {n for n, o in rig.by.items() if rig.parts[o] in ("desk", "lap", "bar") and rig.parts[o] not in p.shows}
    return seen(points(rig, hide))
last = lambda clip: CLIPS[clip][0] - 1
out = []
for a, fa, b, fb in [("arrive", last("arrive"), "breathe", 0), ("breathe", 49, "look", 0), ("look", 75, "breathe", 0), ("breathe", 49, "own", 0), ("own", 55, "breathe", 0), ("breathe", 24, "read-in", 0),
                     ("read-in", 9, "read", 0), ("read", 55, "read-in", 9), ("breathe", 24, "work-in", 0), ("work-in", 25, "typing", 0), ("typing", 47, "work-in", 25), ("hello", 55, "breathe", 0), ("breathe", 24, "hello", 0),
                     ("breathe", 24, "sleep-in", 0), ("sleep-in", 39, "sleep", 0), ("sleep", 71, "sleep-in", 39)]:
    d, n = moved(at(a, fa), at(b, fb))
    out.append(f"{a}>{b} {d:.2f} {n}")
print("CHECK", name, " | ".join(out))
