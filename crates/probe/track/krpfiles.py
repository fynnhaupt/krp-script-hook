"""Writes Kart Racing Pro's track files. Coordinates are the game's: x right, y up, z forward."""
import hashlib, math, struct, zlib

SURFACES = ["ASPH", "BASPH", "CASPH", "CONC", "GRAS", "SAND", "KERB", "SOIL", "LINE", "TURF"]
WALLS = ["CONC", "WIRE", "TYRE", "ARMC", "HAYB", "PLAS"]
GRIP = {"asphalt": (0, 1), "grass": (.02, 3), "sand": (.04, 6), "kerb": (0, 1), "soil": (.02, 3), "concrete": (0, 1)}


def ints(*v): return struct.pack("<%di" % len(v), *v)
def floats(*v): return struct.pack("<%df" % len(v), *v)
def rows(items, code): return ints(len(items)) + b"".join(struct.pack("<%d%s" % (len(i), code), *i) for i in items)


def bounds(points):
    return [min(p[i] for p in points) for i in range(3)] + [max(p[i] for p in points) for i in range(3)]


def order_tree(verts, tris):
    """A bounding tree with one triangle per leaf. Returns the new triangle order and the nodes
    (box, first triangle, count, child, child); children count from 1, 0 is none."""
    mid = [[sum(verts[i][k] for i in t) / 3 for k in range(3)] for t in tris]
    order, nodes = [], []

    def add(ids):
        node, first = len(nodes), len(order)
        box = bounds([verts[i] for t in ids for i in tris[t]])
        nodes.append(None)
        if len(ids) == 1:
            order.append(ids[0])
            nodes[node] = (*box, first, 1, 0, 0)
        else:
            axis = max((0, 1, 2), key=lambda k: box[k + 3] - box[k])
            ids = sorted(ids, key=lambda t: mid[t][axis])
            a, b = add(ids[:len(ids) // 2]), add(ids[len(ids) // 2:])
            nodes[node] = (*box, first, 0, a, b)
        return node + 1

    add(list(range(len(tris))))
    return order, nodes


def weld(verts, tris):
    index, out = {}, []
    new = [tuple(index.setdefault(verts[i], len(index)) for i in t) for t in tris]
    return list(index), new


def centerline(x, z, angle, parts):
    """parts: (length, 0) or (length, radius); a positive radius turns right."""
    segments, total = [], 0.0
    for length, radius in parts:
        a = math.radians(angle)
        c, s = math.cos(a), math.sin(a)
        sweep = math.degrees(length / abs(radius)) if radius else 0.0
        segments.append(ints(1 if radius else 0) + floats(length, radius, sweep, 0, total, c, s, x, -s, c, z, 0, 0, 1))
        if radius:
            cx, cz = x + radius * c, z - radius * s
            angle += math.copysign(sweep, radius)
            a = math.radians(angle)
            x, z = cx - radius * math.cos(a), cz + radius * math.sin(a)
        else:
            x, z = x + length * s, z + length * c
        total += length
    return b"".join(segments), len(segments), total, (x, z, angle)


def trp(start, parts, ground, ground_kinds, walls, wall_kinds, half_width):
    """ground and walls: (verts, tris), clockwise in the game's left-handed axes seen from the visible side."""
    segments, count, total, end = centerline(*start, parts)
    assert math.dist(end[:2], start[:2]) < 1e-3, end
    (gv, gt), (wv, wt) = weld(*ground), weld(*walls)
    order, nodes = order_tree(gv, gt)
    gt, kinds = [gt[i] for i in order], [ground_kinds[i] for i in order]
    box = bounds(gv + wv)
    out = b"TRP\0" + floats(*start, total, *box[:1], box[1] - 2, *box[2:4], box[4] + 20, box[5])
    out += ints(len(GRIP))
    for name, (drop, k) in GRIP.items():
        out += name.encode().ljust(16, b"\0") + floats(.00125 * k, 2, .0025 * k, 5, .005 * k, 10, 0, 35, -drop)
    out += ints(count) + segments
    out += rows(gv, "f") + rows(gt, "i") + ints(*kinds) + ints(*[0] * len(gt))
    out += rows(wv, "f") + rows(wt, "i") + ints(*wall_kinds)
    out += ints(len(nodes)) + b"".join(struct.pack("<6f4i", *n) for n in nodes)
    n = math.ceil(total / 1.8)
    ext = floats(-half_width, half_width) + ints(n) + floats(*[-half_width, half_width] * n)
    return out + ext + b"EXT\0" + ints(len(ext) + 8)


def texture(name, width, height, rgba):
    pack = zlib.compressobj(9, zlib.DEFLATED, -15)
    data = pack.compress(rgba) + pack.flush()
    return (name.encode().ljust(100, b"\0") + ints(0, width, height) + hashlib.md5(rgba).digest() + ints(0)
            + ints(len(data) + 8, 0, 0) + data + ints(0))


def flat(items): return b"".join(struct.pack("<%df" % len(i), *i) for i in items)


def visible(corners, uv_sets):
    """One mesh and its tree, a single node that draws every material."""
    pos, uv, normal, tangent, tris, parts = [], [], [], [], [], []
    for m, triangles in enumerate(corners):
        v0, t0 = len(pos), len(tris)
        seen = {}
        for t in triangles:
            for c in t:
                if c not in seen:
                    seen[c] = len(pos)
                    pos.append(c[0]); normal.append(c[1]); uv.append(c[2])
                    tangent.append((1, 0, 0, 1) if abs(c[1][0]) < .9 else (0, 0, 1, 1))
            tris.append(tuple(seen[c] for c in t))
        if triangles:
            parts.append(ints(0, m, t0, len(tris) - t0, v0, len(pos) - v0))
    mesh = ints(len(pos)) + flat(pos) + flat(uv) * uv_sets + floats(*[1] * 4 * len(pos)) + flat(normal) + flat(tangent) + rows(tris, "i")
    return mesh, ints(1) + floats(*bounds(pos)) + ints(0, 0, len(tris), 0) + ints(len(parts)) + b"".join(parts)


def map_file(materials, corners, ground, casters):
    """materials: (name, width, height, rgba). corners: per material a list of triangles, each three
    (position, normal, uv). ground: (verts, tris) of the drivable surface; casters: the same for
    whatever throws shadows. The game reads the first node of every tree unchecked, so none may be empty."""
    out = b"MAP\0" + ints(len(materials))
    for m in range(len(materials)):
        out += ints(0) + floats(*[1] * 6) + ints(0, 0, 0, 0, m + 1, 0, 0)
    mesh, tree = visible(corners, 3)
    out += mesh + tree
    out += ints(len(materials)) + b"".join(texture(*m) + ints(0) for m in materials)
    out += ints(0)                 # ground areas
    cv, ct = weld(*casters)
    out += ints(len(cv)) + flat(cv) + floats(*[0] * 2 * len(cv)) + rows(ct, "i") + ints(0)
    out += ints(1) + floats(*bounds(cv)) + ints(0, 0, len(ct), 0) + ints(1) + ints(0, 0, len(ct), 0, len(cv))
    gv, gt = weld(*ground)
    order, nodes = order_tree(gv, gt)
    out += rows(gv, "f") + rows([gt[i] for i in order], "i") + ints(len(nodes))
    for n in nodes:
        out += struct.pack("<6f4i", *n[:6], n[8], n[9], n[7], n[6])
    # what a wet track reflects: everything that stands up, upside down with its normals kept
    upright = [[t for t in triangles if max(c[0][1] for c in t) > .1] for triangles in corners]
    mesh, tree = visible([[[((x, -y, z), n, uv) for (x, y, z), n, uv in t] for t in triangles] for triangles in upright], 2)
    return out + mesh + tree + ints(*[0] * 12) + ints(0, 0, 0)
