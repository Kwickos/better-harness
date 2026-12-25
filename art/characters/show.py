"""Pictures of one character: blender -b -P show.py -- name out what [fine]
what: `sheet` (four views, tests, .blend) or a close-up of its list."""
import importlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wear import *  # noqa: F403

name, out, what, fine = (sys.argv[sys.argv.index("--") + 1 :] + ["4"])[:4]
module = importlib.import_module(name)
W, H, UNIT = 620, 1160, 1040 / 6.95
s = scene(W, H) if what == "sheet" else scene(420, 420)
col = bpy.data.collections.new(name)
s.collection.children.link(col)
c = module.build(col)
c.reset()
own_light(s, *[[f"{name} {p}" for p in g] for g in c.own])

if what == "sheet":
    print("CHECK", name, "triangles", sum(r["triangles"] for r in c.report.values()))
    for part, r in c.report.items():
        bad = {k: v[:4] for k, v in r.items() if k != "triangles" and v}
        if bad:
            print("CHECK", name, "MESH", part, json.dumps(bad))
    count, clips, held = tested(c)
    print("CHECK", name, count, "pairs, clips:", clips or "none")
    print("CHECK", name, "do not touch:", [k for k, n in held.items() if not n] or "none")
    tall = H / UNIT
    # Same scale and same floor for all; the tall ones only use more of the picture.
    lens(s, tall, (0, 0, 3.22 + (tall - 6.95) / 2))
    for i, angle in enumerate((0, -30, -90, -205)):
        c.turn("root", z=angle)
        s.camera.location.x = getattr(module, "SHIFT", (0, 0, 0, -0.32))[i]
        shoot(s, f"{out}/{name}-{i}.png", int(fine))
    s.camera.location.x = 0
    c.turn("root", z=-30)
    s.render.engine = "BLENDER_EEVEE"
    bpy.ops.wm.save_as_mainfile(filepath=f"{out}/{name}.blend")
else:
    row = int(what)
    tall, at, angles = module.CLOSE[row]
    for i, angle in enumerate(angles):
        c.turn("root", z=angle)
        bpy.context.view_layer.update()
        r = math.radians(angle)
        lens(s, tall, (at[0] * math.cos(r) - at[1] * math.sin(r), at[0] * math.sin(r) + at[1] * math.cos(r), at[2]))
        shoot(s, f"{out}/{name}-c{row}{i}.png", int(fine))
