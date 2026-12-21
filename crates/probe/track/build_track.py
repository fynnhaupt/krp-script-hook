"""Builds the test track's geometry in Blender and writes it as a track for the game.

`probe.ps1 track` runs it and installs the result:
blender --background --factory-startup --python build_track.py -- <output folder>
"""
import math, os, struct, sys
import bpy

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import krpfiles
from loop import ARC, LENGTH, RADIUS, STRAIGHT, center

SCENE, TRACK = "krp_testtrack", "krptest"
HALF_X, HALF_Y, CELL = 200, 80, 10
WIDTH = 8.0  # of the loop
WALL_H = 2.0
# name prefix -> first x on the row y -70..-60
PADS = {"TRKGRAS": -80, "TRKSAND": -40, "TRKKERB": 0, "TRKCONC": 40, "TRKSOIL": 80, "TRKBASPH": 120}
PAD_LEN = 20
# track id -> first pit stall, metres along the south straight and to its right; always heading +x
STARTS = {TRACK: (5, 0), TRACK + "_pads": (2, 35), TRACK + "_ramp": (60, -95)}
RAMP_X, RAMP_Y, RAMP_LEN, RAMP_TOP, RAMP_H = 0, 60, 20, 10, 2.0
COLORS = {
    "asphalt": (92, 92, 96), "gras": (60, 130, 50), "sand": (214, 190, 120), "kerb": (200, 40, 40),
    "conc": (170, 170, 165), "soil": (120, 80, 45), "basph": (60, 60, 75), "ramp": (230, 130, 30),
    "north": (40, 80, 210), "east": (210, 40, 40), "south": (40, 170, 70), "west": (235, 205, 40),
    "line": (245, 245, 245), "mark": (255, 0, 255),
}


def write_tga(path, rgb, grid):
    n = 256
    line = tuple(min(255, c + 70) for c in rgb)
    rows = bytearray()
    for y in range(n):
        for x in range(n):
            edge = grid and (x < 3 or y < 3 or x >= n - 3 or y >= n - 3)
            noise = ((x * 7919 ^ y * 104729) % 9) - 4
            c = line if edge else tuple(max(0, min(255, v + noise)) for v in rgb)
            rows += bytes((c[2], c[1], c[0]))
    with open(path, "wb") as f:
        f.write(struct.pack("<BBBHHBHHHHBB", 0, 0, 2, 0, 0, 0, 0, 0, n, n, 24, 0) + rows)


class Builder:
    def __init__(self, scene, folder):
        self.scene, self.folder, self.mats = scene, folder, {}

    def material(self, key):
        if key not in self.mats:
            path = os.path.join(self.folder, key + ".tga")
            write_tga(path, COLORS[key], key not in ("line", "mark"))
            mat = bpy.data.materials.new("krp_" + key)
            mat.use_nodes = True
            nodes = mat.node_tree.nodes
            bsdf = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")
            tex = nodes.new("ShaderNodeTexImage")
            tex.image = bpy.data.images.load(path)
            mat.node_tree.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
            bsdf.inputs["Roughness"].default_value = 1.0
            self.mats[key] = mat
        return self.mats[key]

    def mesh(self, name, key, quads):
        """quads: four corners, counter-clockwise seen from the visible side, each (x, y, z, u, v)."""
        verts, faces, uvs = [], [], []
        for q in quads:
            faces.append(tuple(range(len(verts), len(verts) + 4)))
            verts += [c[:3] for c in q]
            uvs += [c[3:] for c in q]
        me = bpy.data.meshes.new(name)
        me.from_pydata(verts, [], faces)
        layer = me.uv_layers.new(name="UVMap")
        for i, uv in enumerate(uvs):
            layer.data[i].uv = uv
        me.materials.append(self.material(key))
        me.update()
        ob = bpy.data.objects.new(name, me)
        self.scene.collection.objects.link(ob)
        return ob


def flat(x0, y0, x1, y1, z=0.0):
    return [(x, y, z, x / CELL, y / CELL) for x, y in ((x0, y0), (x1, y0), (x1, y1), (x0, y1))]


def wall(ax, ay, bx, by, h=WALL_H, hb=None):
    """Visible from the left of a -> b."""
    length = math.hypot(bx - ax, by - ay)
    hb = h if hb is None else hb
    return [(bx, by, 0, length / CELL, 0), (ax, ay, 0, 0, 0), (ax, ay, h, 0, h / CELL), (bx, by, hb, length / CELL, hb / CELL)]


def ribbon(offset, half, z, step=2.0):
    total = LENGTH
    n = round(total / step)
    pts = []
    for i in range(n + 1):
        x, y, a = center(total * i / n)
        nx, ny = -math.sin(a), math.cos(a)
        pts.append(((x + nx * (offset - half), y + ny * (offset - half)), (x + nx * (offset + half), y + ny * (offset + half))))
    return [[(*p[0], z, 0, 0), (*q[0], z, 1, 0), (*q[1], z, 1, 1), (*p[1], z, 0, 1)] for p, q in zip(pts, pts[1:])]


def build(folder):
    os.makedirs(folder, exist_ok=True)
    old = bpy.data.scenes.get(SCENE)
    if old:
        for ob in list(old.collection.objects):
            bpy.data.objects.remove(ob, do_unlink=True)
        scene = old
    else:
        scene = bpy.data.scenes.new(SCENE)
    scene.unit_settings.system = "METRIC"
    b = Builder(scene, folder)

    asphalt = []
    ramp_end = RAMP_X + 2 * RAMP_LEN + RAMP_TOP
    for x in range(-HALF_X, HALF_X, CELL):
        for y in range(-HALF_Y, HALF_Y, CELL):
            pad = y == -70 and any(x0 <= x < x0 + PAD_LEN for x0 in PADS.values())
            ramp = y == RAMP_Y and RAMP_X <= x < ramp_end
            if not pad and not ramp:
                asphalt.append(flat(x, y, x + CELL, y + CELL))
    b.mesh("TRKASPH_GROUND", "asphalt", asphalt)
    for name, x in PADS.items():
        b.mesh(name + "_PAD", name[3:].lower(), [flat(x + i, -70, x + i + CELL, -60) for i in range(0, PAD_LEN, CELL)])

    y0, y1, h = RAMP_Y, RAMP_Y + CELL, RAMP_H
    xs = [(RAMP_X, 0), (RAMP_X + RAMP_LEN, h), (RAMP_X + RAMP_LEN + RAMP_TOP, h), (ramp_end, 0)]
    top, side = [], []
    for (xa, za), (xb, zb) in zip(xs, xs[1:]):
        top.append([(xa, y0, za, xa / CELL, 0), (xb, y0, zb, xb / CELL, 0), (xb, y1, zb, xb / CELL, 1), (xa, y1, za, xa / CELL, 1)])
        side += [wall(xb, y0, xa, y0, zb, za), wall(xa, y1, xb, y1, za, zb)]
    b.mesh("TRKASPH_RAMP", "ramp", top)
    b.mesh("WLLCONC_RAMP", "conc", side)

    X, Y = HALF_X, HALF_Y
    b.mesh("WLLCONC_SOUTH", "south", [wall(x, -Y, x + CELL, -Y) for x in range(-X, X, CELL)])
    b.mesh("WLLCONC_EAST", "east", [wall(X, y, X, y + CELL) for y in range(-Y, Y, CELL)])
    b.mesh("WLLCONC_NORTH", "north", [wall(x + CELL, Y, x, Y) for x in range(-X, X, CELL)])
    b.mesh("WLLCONC_WEST", "west", [wall(-X, y + CELL, -X, y) for y in range(-Y, Y, CELL)])

    b.mesh("DECAL_EDGES", "line", ribbon(WIDTH / 2, 0.08, 0.02) + ribbon(-WIDTH / 2, 0.08, 0.02))
    # the finish line, 60 m into the loop, and a cross at the origin
    b.mesh("DECAL_MARKS", "mark", [flat(-40.25, -34, -39.75, -26, 0.025), flat(-1, -0.1, 1, 0.1, 0.025), flat(-0.1, 0.1, 0.1, 1, 0.025), flat(-0.1, -1, 0.1, -0.1, 0.025)])
    return scene


def export(scene, folder):
    """Writes the scene as a track. Game x = Blender x, game z = Blender y, height is y."""
    materials, corners, slots = [], [], {}
    ground, walls, casters, ground_kinds, wall_kinds = ([], []), ([], []), ([], []), [], []
    for ob in sorted(scene.collection.objects, key=lambda o: o.name):
        me = ob.data
        me.calc_loop_triangles()
        uvs = me.uv_layers[0].data
        key = me.materials[0].name
        if key not in slots:
            slots[key] = len(materials)
            rgb_key = key.split("krp_")[1].split(".")[0]
            with open(os.path.join(folder, rgb_key + ".tga"), "rb") as f:
                bgr = f.read()[18:]
            rgba = bytearray(b"\xff" * (len(bgr) // 3 * 4))
            rgba[0::4], rgba[1::4], rgba[2::4] = bgr[2::3], bgr[1::3], bgr[0::3]
            materials.append((rgb_key, 256, 256, bytes(rgba)))
            corners.append([])
        game = lambda v: (round(v[0], 5), round(v[2], 5), round(v[1], 5))
        surface = ob.name.split("_")[0]
        for t in me.loop_triangles:
            corners[slots[key]].append([(game(me.vertices[me.loops[l].vertex_index].co), game(t.normal), tuple(uvs[l].uv)) for l in t.loops])
            for prefix, names, (verts, tris), kinds in (("TRK", krpfiles.SURFACES, ground, ground_kinds), ("WLL", krpfiles.WALLS, walls, wall_kinds)):
                if surface.startswith(prefix):
                    n = len(verts)
                    verts += [game(me.vertices[i].co) for i in t.vertices]
                    tris.append((n, n + 2, n + 1))
                    kinds.append(names.index(surface[3:]))
            if ob.name.startswith("WLL") or ob.name == "TRKASPH_RAMP":
                n = len(casters[0])
                casters[0].extend(game(me.vertices[i].co) for i in t.vertices)
                casters[1].append((n, n + 1, n + 2))
    bend = (ARC / 2, -RADIUS)
    parts = [(STRAIGHT, 0), bend, bend] * 2
    files = {
        ".trp": krpfiles.trp((-STRAIGHT / 2, -RADIUS, 90.0), parts, ground, ground_kinds, walls, wall_kinds, WIDTH / 2),
        ".map": krpfiles.map_file(materials, corners, ground, casters),
        ".tga": preview(),
    }
    for track, start in STARTS.items():
        target = os.path.join(folder, track)
        os.makedirs(target, exist_ok=True)
        for ext, data in {**files, **{k: v.encode("latin1") for k, v in texts(track, start).items()}}.items():
            with open(os.path.join(target, track + ext), "wb") as f:
                f.write(data)
    return folder


def preview():
    n = 256
    img = bytearray(bytes((60, 110, 50)) * n * n)
    for i in range(2000):
        x, y, _ = center(i * LENGTH / 2000)
        px, py = round(n / 2 + x * .75), round(n / 2 + y * .75)
        for dx in range(-2, 3):
            for dy in range(-2, 3):
                o = ((py + dy) * n + px + dx) * 3
                img[o:o + 3] = b"\xf0\xf0\xf0"
    return struct.pack("<BBBHHBHHHHBB", 0, 0, 2, 0, 0, 0, 0, 0, n, n, 24, 0) + img


def block(name, body, depth=0):
    pad = "\t" * depth
    lines = [pad + name, pad + "{"]
    for k, v in body.items():
        if isinstance(v, dict):
            lines.append(block(k, v, depth + 1))
        else:
            lines.append("%s\t%s = %s" % (pad, k, v))
    return "\n".join(lines + [pad + "}"])


def texts(track, start):
    rgb = lambda r, g, b: {"red": r, "green": g, "blue": b}
    weather = lambda sky: {"ambient": rgb(.6, .6, .6), "sun_color": rgb(.5, .5, .5), "fog": {"density": 0, **rgb(1, 1, 1)},
                           "sky": "*%ssky.edf" % sky, "sky_color": rgb(.8, .85, .9)}
    line = lambda long, half=WIDTH / 2: {"line": 0, "long": long, "left": -half, "right": half}
    long, lat = start
    pit = {"numstalls": 10, "starttype": 1, "startstartlong": long, "startdifflong": 0, "startstartlat": lat, "startendlat": lat,
           "startanglerel": 0, "startposx": 0, "startposz": 0, "startspacingx": 0, "startspacingz": 0, "startangleabs": 0, "startcolumns": 1}
    pit.update({"start_stall%d" % i: {"long": long, "lat": lat + 3 * i, "angle": 0} for i in range(10)})
    grid = {"numstalls": 10, "type": 0, "posx": 0, "posz": 0, "angle": 0, "numstallsperrow": 2, "distfromstartline": 1, "lanespacing": 2,
            "rowspacing": 4, "difflat": 0, "lanewidth": 4, "latshift": 0, "side": 1}
    grid.update({"stall%d" % i: {"long": 59 - 2 * i, "lat": 2 if i % 2 == 0 else -2, "angle": 0} for i in range(10)})
    rdf = [block(n, line(long)) for n, long in (("finish_line", 60), ("speedtrap_line", 90), ("split1", 250), ("split2", 400))]
    rdf += [block("pit_lane", pit), block("starting_grid", grid), "corridor0 = -2", "corridor1 = 2", "num_checkpoints = 3"]
    rdf += [block("checkpoint%d" % i, {"long": long, "left": -WIDTH, "right": WIDTH, "penalty": 5, "line": 0, "start": 0}) for i, long in enumerate((160, 300, 480))]
    camera = {"type": 0, "pos": "0, 12, 0", "fov": 60, "rot": 180, "limit": {"enable": 0, "start": 0, "end": 0},
              "autozoom": {"enable": 1, "reference": .2, "min": 5, "max": 50}}
    return {
        ".ini": "[info]\nname=%s\nshort_name=%s\nlength=%d\naltitude=0\n\n[ui]\npic=%s.tga\npic_info=%s.tga\nauthor=krp-script-hook\nlocation=-\n\n"
                "[weather]\ncloudy_prob = 0\nrainy_prob = 0\n\n[data]\ncode = 1\n\n[photo]\nlong = 15\nlat = 0\nangle = 30\n"
                % (track, track, round(LENGTH), track, track),
        ".amb": "\n".join([block("sun_position", {"x": .5, "y": .8, "z": -.6})] + [block(w, weather(w)) for w in ("clear", "cloudy", "rainy")]) + "\n",
        ".rdf": "\n".join(rdf) + "\n",
        ".tsc": "numcamset = 1\n\n" + block("camset0", {"name": "Trackside", "surface": 0, "numcameras": 1, "camera0": camera}) + "\n",
    }


if __name__ == "__main__":
    out = os.path.abspath(sys.argv[sys.argv.index("--") + 1])
    print("EXPORTED", export(build(out), out))
