"""Shared Blender aircraft builder, zero-clipping control surfaces, variable-area nozzles,
structural slicing, and binary packing for assets/models.bin.

Game coordinate convention: +X right, +Y up, -Z forward (nose at -Z, nozzles at +Z).
"""
import math
import struct
from pathlib import Path

import bpy
import bmesh
import numpy as np
from mathutils import Vector

# Material IDs (must match client/src/gfx/wgsl/model.wgsl)
SKIN, METAL, BLACK, GLASS, RED = 0, 1, 2, 3, 4
# Separate from BLACK, which the game treats as a hot exhaust behind the wing.
SEAL, EDGE, NAV = 25, 26, 27

PLANES = [
    "f16", "f14", "typhoon", "rafale", "f35", "mig29",
    "gripen", "j20", "f22", "mig31", "su35", "su57",
]

# Exact nose Z matching rules/src/planes.rs
TARGET_NOSE = {
    "f16": -7.50, "f14": -10.15, "typhoon": -7.89, "rafale": -7.62,
    "f35": -7.85, "mig29": -8.06, "gripen": -7.05, "j20": -10.20,
    "f22": -9.45, "mig31": -11.35, "su35": -10.95, "su57": -10.05,
}

# Shared anatomical break planes (MUST stay in sync with client/src/gfx/assets.rs!)
# (nose_z, wing_root_x, wing_outer_x, fin_y, fin_z, stab_z, twin_fins, canards)
BREAK_PLANES = [
    (-2.00, 1.30, 3.35, 0.72, 2.20, 4.10, False, False),  # 0: f16
    (-2.10, 2.25, 5.60, 0.85, 4.50, 5.05, True,  False),  # 1: f14
    (-1.60, 1.35, 3.95, 0.90, 2.00, -3.30, False, True),  # 2: typhoon
    (-1.00, 1.45, 4.15, 0.82, 2.00, -0.35, False, True),  # 3: rafale
    (-2.20, 1.65, 3.85, 0.75, 3.20, 4.30, True,  False),  # 4: f35
    (-2.30, 1.65, 4.05, 0.70, 3.20, 4.45, True,  False),  # 5: mig29
    (-1.70, 1.15, 2.95, 0.65, 1.80, -0.55, False, True),  # 6: gripen
    (-4.20, 1.90, 4.35, 0.70, 6.20, -0.70, True,  True),  # 7: j20
    (-2.70, 2.15, 4.45, 0.70, 2.20, 4.35, True,  False),  # 8: f22
    (-3.20, 2.05, 4.70, 0.85, 3.30, 5.70, True,  False),  # 9: mig31
    (-3.30, 2.15, 5.95, 0.68, 2.60, 4.65, True,  False),  # 10: su35
    (-2.90, 2.55, 5.00, 0.65, 3.60, 4.10, True,  False),  # 11: su57
]

DTYPE = np.dtype([
    ("p", "<i2", 3), ("m", "<i2"), ("n", "i1", 4),
    ("hinge", "<i2", 4), ("axis", "i1", 4), ("moves", "i1", 4),
])


# ---------------------------------------------------------------------------
# Binary I/O for models.bin
# ---------------------------------------------------------------------------

def read_models_bin(path):
    data = Path(path).read_bytes()
    count, = struct.unpack_from("<I", data)
    off = 4
    raw_records = []
    parsed = []
    for _ in range(count):
        scale, corners = struct.unpack_from("<fI", data, off)
        end = off + 8 + 28 * corners
        raw_records.append(data[off:end])
        arr = np.frombuffer(data, dtype=DTYPE, count=corners, offset=off + 8).copy()
        v = arr["p"].astype(np.float32) / 32767.0 * scale
        n = arr["n"][:, :3].astype(np.float32) / 127.0
        m = arr["m"].astype(np.int16)
        hinge = arr["hinge"][:, :3].astype(np.float32) / 32767.0 * scale
        nozzle_deg = arr["hinge"][:, 3].astype(np.float32) / 32767.0 * 127.0
        axis = arr["axis"][:, :3].astype(np.float32) / 127.0
        moves = arr["moves"].astype(np.float32)
        parsed.append({
            "scale": scale,
            "v": v.reshape(-1, 3, 3),
            "n": n.reshape(-1, 3, 3),
            "m": m.reshape(-1, 3)[:, 0],
            "hinge": hinge.reshape(-1, 3, 3)[:, 0],
            "nozzle_deg": nozzle_deg.reshape(-1, 3)[:, 0],
            "axis": axis.reshape(-1, 3, 3)[:, 0],
            "moves": moves.reshape(-1, 3, 4)[:, 0],
        })
        off = end
    assert off == len(data)
    return parsed, raw_records


def pack_model(d):
    v = d["v"].reshape(-1, 3)
    n = d["n"].reshape(-1, 3)
    n_len = np.linalg.norm(n, axis=1, keepdims=True)
    n = np.where(n_len > 1e-6, n / np.maximum(n_len, 1e-6), np.array([0.0, 1.0, 0.0]))
    scale = float(np.abs(v).max())
    corners = len(v)
    rec = np.zeros(corners, dtype=DTYPE)
    rec["p"] = np.clip(np.round(v / scale * 32767.0), -32767, 32767).astype(np.int16)
    rec["m"] = np.repeat(d["m"], 3).astype(np.int16)
    rec["n"][:, :3] = np.clip(np.round(n * 127.0), -127, 127).astype(np.int8)
    hinge3 = np.repeat(d["hinge"], 3, axis=0)
    axis3 = np.repeat(d["axis"], 3, axis=0)
    moves3 = np.repeat(d["moves"], 3, axis=0)
    nozzle_deg = d.get("nozzle_deg", np.zeros(len(d["m"]), dtype=np.float32))
    nozzle_deg3 = np.repeat(nozzle_deg, 3, axis=0)
    ax_len = np.linalg.norm(axis3, axis=1, keepdims=True)
    axis3 = np.where(ax_len > 1e-6, axis3 / np.maximum(ax_len, 1e-6), 0.0)
    rec["hinge"][:, :3] = np.clip(np.round(hinge3 / scale * 32767.0), -32767, 32767).astype(np.int16)
    rec["hinge"][:, 3] = np.clip(np.round(nozzle_deg3 / 127.0 * 32767.0), -32767, 32767).astype(np.int16)
    rec["axis"][:, :3] = np.clip(np.round(axis3 * 127.0), -127, 127).astype(np.int8)
    rec["moves"] = np.clip(np.round(moves3), -127, 127).astype(np.int8)
    return struct.pack("<fI", scale, corners) + rec.tobytes()


# ---------------------------------------------------------------------------
# Blender mesh extraction & merging
# ---------------------------------------------------------------------------

def extract_evaluated_triangles(obj, mat_id, hinge, axis, moves, nozzle_deg=0.0):
    dg = bpy.context.evaluated_depsgraph_get()
    eval_obj = obj.evaluated_get(dg)
    me = eval_obj.to_mesh()
    me.calc_loop_triangles()

    verts = np.empty(len(me.vertices) * 3, dtype=np.float32)
    me.vertices.foreach_get("co", verts)
    verts = verts.reshape(-1, 3)

    ntris = len(me.loop_triangles)
    if ntris == 0:
        eval_obj.to_mesh_clear()
        return None

    tri_loops = np.empty(ntris * 3, dtype=np.int32)
    me.loop_triangles.foreach_get("loops", tri_loops)

    loop_verts = np.empty(len(me.loops), dtype=np.int32)
    me.loops.foreach_get("vertex_index", loop_verts)

    corner_normals = np.empty(len(me.loops) * 3, dtype=np.float32)
    me.corner_normals.foreach_get("vector", corner_normals)
    corner_normals = corner_normals.reshape(-1, 3)

    v_out = verts[loop_verts[tri_loops]].reshape(ntris, 3, 3)
    n_out = corner_normals[tri_loops].reshape(ntris, 3, 3)

    area = np.linalg.norm(np.cross(v_out[:, 1] - v_out[:, 0], v_out[:, 2] - v_out[:, 0]), axis=1)
    keep = area > 1e-7
    v_out = v_out[keep]
    n_out = n_out[keep]
    ntris = len(v_out)

    if mat_id is None:
        materials = np.empty(len(me.loop_triangles), dtype=np.int32)
        me.loop_triangles.foreach_get("material_index", materials)
        materials = materials[keep].astype(np.int16)
    else:
        materials = np.full(ntris, mat_id, dtype=np.int16)
    eval_obj.to_mesh_clear()
    if ntris == 0:
        return None

    return {
        "v": v_out.astype(np.float32),
        "n": n_out.astype(np.float32),
        "m": materials,
        "hinge": np.tile(np.asarray(hinge, dtype=np.float32), (ntris, 1)),
        "nozzle_deg": np.full(ntris, float(nozzle_deg), dtype=np.float32),
        "axis": np.tile(np.asarray(axis, dtype=np.float32), (ntris, 1)),
        "moves": np.tile(np.asarray(moves, dtype=np.float32), (ntris, 1)),
    }


def merge_parts(parts):
    parts = [p for p in parts if p is not None and len(p["v"]) > 0]
    keys = ("v", "n", "m", "hinge", "nozzle_deg", "axis", "moves")
    return {k: np.concatenate([p[k] for p in parts], axis=0) for k in keys}


def naca_thickness(t, max_t=1.0):
    t = max(0.0, min(1.0, t))
    return max_t * 5.0 * (
        0.2969 * math.sqrt(t)
        - 0.1260 * t
        - 0.3516 * t * t
        + 0.2843 * t * t * t
        - 0.1036 * t * t * t * t
    )


def _norm3(v):
    arr = np.asarray(v, dtype=np.float32)
    l = float(np.linalg.norm(arr))
    return arr / l if l > 1e-6 else np.zeros(3, dtype=np.float32)


class BlenderJetBuilder:
    def __init__(self, name):
        self.name = name
        bpy.ops.wm.read_factory_settings(use_empty=True)
        self.submeshes = []

    def _finish_bmesh(self, bm, mat_id, subdiv=0, sharp_deg=36.0, crease_deg=34.0,
                      hinge=(0, 0, 0), axis=(0, 0, 0), moves=(0, 0, 0, 0), nozzle_deg=0.0):
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)

        crease_layer = bm.edges.layers.float.verify()
        crease_rad = math.radians(crease_deg)
        sharp_rad = math.radians(sharp_deg)
        for e in bm.edges:
            if e[crease_layer] > 0.01:
                if e[crease_layer] >= 0.8:
                    e.smooth = False
                continue
            if len(e.link_faces) < 2:
                e[crease_layer] = 1.0
                e.smooth = False
            else:
                ang = e.calc_face_angle(0.0)
                if ang >= crease_rad:
                    e[crease_layer] = 1.0
                e.smooth = ang < sharp_rad
        for f in bm.faces:
            f.smooth = True

        me = bpy.data.meshes.new("part")
        bm.to_mesh(me)
        bm.free()

        obj = bpy.data.objects.new("part", me)
        bpy.context.scene.collection.objects.link(obj)
        bpy.context.view_layer.objects.active = obj

        # Preserve control cage and pivot metadata for tools/blender_files.py.
        obj["material_id"] = -1 if mat_id is None else mat_id
        if any(moves) or abs(nozzle_deg) > 1e-4:
            obj["pivot"] = list(map(float, hinge))
            obj["axis"] = list(map(float, _norm3(axis)))
            obj["degrees"] = list(map(float, moves))
            if abs(nozzle_deg) > 1e-4:
                obj["nozzle_deg"] = float(nozzle_deg)

        if subdiv > 0:
            sub = obj.modifiers.new("Subsurf", "SUBSURF")
            sub.subdivision_type = "CATMULL_CLARK"
            sub.levels = subdiv
            sub.render_levels = subdiv
            sub.use_creases = True
            sub.boundary_smooth = "PRESERVE_CORNERS"

            dg = bpy.context.evaluated_depsgraph_get()
            eval_me = obj.evaluated_get(dg).to_mesh()
            bm2 = bmesh.new()
            bm2.from_mesh(eval_me)
            obj.evaluated_get(dg).to_mesh_clear()

            for e in bm2.edges:
                if len(e.link_faces) < 2:
                    e.smooth = False
                else:
                    e.smooth = e.calc_face_angle(0.0) < sharp_rad
            for f in bm2.faces:
                f.smooth = True

            me2 = bpy.data.meshes.new("part_w")
            bm2.to_mesh(me2)
            bm2.free()
            obj2 = bpy.data.objects.new("part_w", me2)
            bpy.context.scene.collection.objects.link(obj2)
            obj = obj2

        part = extract_evaluated_triangles(obj, mat_id, hinge, _norm3(axis), moves, nozzle_deg=nozzle_deg)
        if part is not None:
            self.submeshes.append(part)

    def add_loft(
        self,
        stations,
        x_offset=0.0,
        sides=28,
        shape_top=1.0,
        shape_bot=1.0,
        chine=0.0,
        dorsal_ridge=0.0,
        rake_front=0.0,
        rake_back=0.0,
        mat_id=SKIN,
        subdiv=1,
        sharp_deg=38.0,
        cap_front=True,
        cap_back=True,
        crease_chine=False,
        hinge=(0, 0, 0),
        axis=(0, 0, 0),
        moves=(0, 0, 0, 0),
        nozzle_deg=0.0,
    ):
        bm = bmesh.new()
        crease_layer = bm.edges.layers.float.new("crease_edge")
        angles = [i * (2.0 * math.pi / sides) for i in range(sides)]

        def super_val(v, exp):
            return math.copysign(abs(v) ** exp, v)

        rings = []
        for idx, st in enumerate(stations):
            if len(st) == 4:
                z, y, w, h_top = st
                h_bot = h_top
            else:
                z, y, w, h_top, h_bot = st

            ring = []
            for a in angles:
                ca, sa = math.cos(a), math.sin(a)
                exp = shape_top if sa >= 0 else shape_bot
                u = super_val(ca, exp)
                v = super_val(sa, exp)
                if chine > 0.0:
                    pinch = math.exp(-((sa / 0.28) ** 2))
                    u *= (1.0 + chine * pinch)
                    v *= (1.0 - 0.35 * chine * pinch)
                ridge = min(dorsal_ridge, h_top * 0.1) * max(0.0, sa) ** 6 if sa > 0 else 0.0
                px = x_offset + w * u
                py = y + (h_top * v if sa >= 0 else h_bot * v) + ridge
                pz = z
                if idx == 0 and rake_front != 0.0:
                    pz -= rake_front * (h_top if sa >= 0 else h_bot) * v
                elif idx == len(stations) - 1 and rake_back != 0.0:
                    pz -= rake_back * (h_top if sa >= 0 else h_bot) * v
                ring.append(bm.verts.new((px, py, pz)))
            rings.append(ring)

        for r0, r1 in zip(rings, rings[1:]):
            for j in range(sides):
                jn = (j + 1) % sides
                bm.faces.new((r0[j], r0[jn], r1[jn], r1[j]))

        if crease_chine:
            for r0, r1 in zip(rings, rings[1:]):
                for j in (0, sides // 2):
                    e = bm.edges.get((r0[j], r1[j]))
                    if e is not None:
                        e[crease_layer] = 0.92
                        e.smooth = False

        if cap_front:
            c0 = sum((v.co for v in rings[0]), Vector((0, 0, 0))) / sides
            cv = bm.verts.new(c0)
            for j in range(sides):
                jn = (j + 1) % sides
                bm.faces.new((cv, rings[0][jn], rings[0][j]))
            if len(stations) > 2 and stations[0][2] > 0.12:
                for j in range(sides):
                    jn = (j + 1) % sides
                    e = bm.edges.get((rings[0][j], rings[0][jn]))
                    if e is not None:
                        e[crease_layer] = 1.0
                        e.smooth = False
        if cap_back:
            c1 = sum((v.co for v in rings[-1]), Vector((0, 0, 0))) / sides
            cv = bm.verts.new(c1)
            for j in range(sides):
                jn = (j + 1) % sides
                bm.faces.new((cv, rings[-1][j], rings[-1][jn]))
            if stations[-1][2] > 0.12:
                for j in range(sides):
                    jn = (j + 1) % sides
                    e = bm.edges.get((rings[-1][j], rings[-1][jn]))
                    if e is not None:
                        e[crease_layer] = 1.0
                        e.smooth = False

        self._finish_bmesh(
            bm, mat_id=mat_id, subdiv=subdiv, sharp_deg=sharp_deg,
            hinge=hinge, axis=axis, moves=moves, nozzle_deg=nozzle_deg,
        )

    def shell(self, rings, materials, caps=(None, None), sharp=40, hinge=None, nozzle_deg=0.0):
        """Join cross sections, keeping seams and material boundaries on shared edges."""
        bm = bmesh.new()
        rows = [[bm.verts.new(p) for p in row] for row in rings]
        for a, b, mat in zip(rows[:-1], rows[1:], materials, strict=True):
            for i in range(len(a)):
                face = bm.faces.new((a[i - 1], a[i], b[i], b[i - 1]))
                face.material_index = mat[i] if isinstance(mat, list) else mat
        for row, mat in zip((rows[0], rows[-1]), caps):
            if mat is not None:
                bm.faces.new(row).material_index = mat
        pivot, axis, moves = hinge or ((0, 0, 0), (0, 0, 0), (0, 0, 0, 0))
        self._finish_bmesh(
            bm, None, sharp_deg=sharp, hinge=pivot, axis=axis, moves=moves, nozzle_deg=nozzle_deg
        )

    def fairing(self, x, y, start, end, w, h, mat=SKIN, sides=12):
        self.add_loft(
            [(start + (end - start) * t, y, w * r, h * r)
             for t, r in [(0, .13), (.09, .76), (.27, 1), (.73, .94), (.94, .64), (1, .14)]],
            x_offset=x, sides=sides, mat_id=mat, subdiv=0, sharp_deg=54,
        )

    def add_canopy(self, z_front, y_base, length, width, height, frame_pos=(), spine_end=None):
        # Sculpted bubble canopy with inclined bows, rubber seals, interior cockpit tub
        # & ejection seat silhouette, plus smooth blended dorsal spine.
        tandem = self.name in ("f14", "mig31")
        profile = [
            (0, .09, .05), (.06, .48, .30), (.16, .79, .69), (.26, .94, .91),
            (.38, 1, 1), (.49, 1, .99), (.60, .96, .93), (.72, .87, .80),
            (.85, .68, .59), (1, .38, .30),
        ]
        if tandem:
            profile[5:] = [(.49, 1, .99), (.66, .99, 1), (.77, .97, .98), (.90, .85, .84), (1, .64, .62)]
        times, widths, heights = zip(*profile)
        cuts = set(times)
        for t in frame_pos:
            cuts.update(t + offset / length for offset in (-.068, -.040, .040, .068))
        for t in times:
            if any(abs(t - f) * length < .092 for f in frame_pos):
                cuts.discard(t)
        rings, bands = [], []
        prev = 0.0
        for t in sorted(cuts):
            w = width * np.interp(t, times, widths)
            h = height * np.interp(t, times, heights)
            row = []
            for j in range(17):
                a = math.pi * j / 16
                lift = math.sin(a)
                z = z_front + length * t + .28 * h * lift * (1 - 2 * t)
                row.append((w * math.cos(a), y_base + h * lift, z))
            row.extend([
                (-w * .98, y_base - .065, z_front + length * t),
                (w * .98, y_base - .065, z_front + length * t),
            ])
            if rings:
                gap = min((abs((t + prev) * .5 - f) * length for f in frame_pos), default=1)
                mat = SKIN if gap < .040 else SEAL if gap < .068 else GLASS
                bands.append([SEAL, SEAL] + [mat] * 14 + [SEAL, SEAL, SEAL])
            rings.append(row)
            prev = t
        self.shell(rings, bands, (SEAL, SEAL), sharp=53)

        # Dark sculpted cockpit tub & ejection seat headrest visible inside the canopy.
        seat_ts = (0.36, 0.70) if tandem else (0.44,)
        for st in seat_ts:
            sz = z_front + length * st
            self.add_loft(
                [
                    (sz - 0.16, y_base + height * 0.18, width * 0.34, height * 0.24, height * 0.12),
                    (sz + 0.06, y_base + height * 0.34, width * 0.30, height * 0.30, height * 0.14),
                    (sz + 0.18, y_base + height * 0.44, width * 0.20, height * 0.18, height * 0.08),
                ],
                sides=10, shape_top=0.45, shape_bot=0.55, mat_id=SEAL, subdiv=0, sharp_deg=35,
            )
        # Forward HUD shroud / glareshield silhouette inside windscreen.
        self.add_loft(
            [
                (z_front + length * 0.08, y_base + height * 0.08, width * 0.38, height * 0.14, 0.08),
                (z_front + length * 0.24, y_base + height * 0.15, width * 0.46, height * 0.18, 0.08),
            ],
            sides=10, shape_top=0.42, mat_id=SEAL, subdiv=0, sharp_deg=32,
        )

        # Canopy sill collar.
        self.add_loft(
            [(z_front + length * t, y_base - .07, width * w, .14, .23)
             for t, w in [(0, .25), (.16, .88), (.42, 1.10), (.72, .99), (1.05, .70)]],
            sides=16, shape_top=.74,
        )
        if spine_end is not None:
            start = z_front + length
            self.add_loft(
                [
                    (start - length * .18, y_base - .035, width * .83, height * (.88 if tandem else .68), .26),
                    (start, y_base - .04, width * .89, height * (.79 if tandem else .58), .29),
                    (start + .42 * (spine_end - start), y_base - .088, width * .88, height * .42, .32),
                    (spine_end, y_base - .39, width * .22, .052, .15),
                ],
                sides=16, shape_top=.84, sharp_deg=48,
            )

    def rails(self, x, y, start, end, width=.076):
        for side in (-1, 1):
            self.add_loft(
                [(start, y, width * .46, .055), (start + .26, y, width, .10),
                 (end - .19, y, width, .082), (end, y, width * .66, .049)],
                x_offset=x * side, sides=8, shape_top=.38, shape_bot=.38, subdiv=0,
            )
            self.fairing((x + width * .8) * side, y, start + .22, start + .51, .038, .045, NAV, 8)
            self.add_loft(
                [(start + .44, y - .067, .035, .038), (end - .13, y - .067, .035, .038)],
                x_offset=(x + width * .77) * side, sides=6, mat_id=SEAL, subdiv=0,
            )

    def add_airfoil_wing(self, stations, mirror=True, camber=0.015, mat_id=SKIN, hinge_info=None, chord_pts=7):
        sides_list = (-1, 1) if mirror else (1,)
        for s in sides_list:
            bm = bmesh.new()
            crease_layer = bm.edges.layers.float.new("crease_edge")
            ts = [0.5 * (1.0 - math.cos(math.pi * i / chord_pts)) for i in range(chord_pts + 1)]
            rings = []
            for x, y, z_le, z_te, half_t in stations:
                chord = z_te - z_le
                pts = []
                for t in ts:
                    ht = naca_thickness(t, half_t)
                    yc = camber * chord * 4.0 * t * (1.0 - t)
                    pts.append((s * x, y + yc + ht, z_le + t * chord))
                for i in range(chord_pts - 1, 0, -1):
                    t = ts[i]
                    ht = naca_thickness(t, half_t)
                    yc = camber * chord * 4.0 * t * (1.0 - t)
                    pts.append((s * x, y + yc - ht, z_le + t * chord))
                if s < 0:
                    pts = [pts[0]] + list(reversed(pts[1:]))
                rings.append([bm.verts.new(p) for p in pts])

            nring = len(rings[0])
            for r0, r1 in zip(rings, rings[1:]):
                for j in range(nring):
                    jn = (j + 1) % nring
                    bm.faces.new((r0[j], r1[j], r1[jn], r0[jn]))

            for ring, rev in ((rings[0], True), (rings[-1], False)):
                c = sum((v.co for v in ring), Vector((0, 0, 0))) / nring
                cv = bm.verts.new(c)
                for j in range(nring):
                    jn = (j + 1) % nring
                    bm.faces.new((cv, ring[jn], ring[j]) if rev else (cv, ring[j], ring[jn]))
                for j in range(nring):
                    jn = (j + 1) % nring
                    e = bm.edges.get((ring[j], ring[jn]))
                    if e is not None:
                        e[crease_layer] = 1.0
                        e.smooth = False

            te_idx = chord_pts if s > 0 else (nring - chord_pts)
            for r0, r1 in zip(rings, rings[1:]):
                e = bm.edges.get((r0[te_idx], r1[te_idx]))
                if e is not None:
                    e[crease_layer] = 1.0
                    e.smooth = False

            if hinge_info is not None:
                h_pt, h_ax, h_mv = hinge_info(s)
            else:
                h_pt, h_ax, h_mv = (0, 0, 0), (0, 0, 0), (0, 0, 0, 0)

            self._finish_bmesh(bm, mat_id=mat_id, subdiv=0, sharp_deg=42.0, hinge=h_pt, axis=h_ax, moves=h_mv)

    def add_wing_with_controls(
        self, planform, y_root=0.0, dihedral=0.0, thickness_ratio=0.045, flap_frac=0.22, elevon=False
    ):
        """Build main wing + zero-clipping hinged trailing-edge control surfaces.

        Key anti-clipping features:
        - Main wing trailing edge terminates at `pivot - 0.015` (cove gap).
        - Control surfaces start at `pivot + 0.014` with a rounded leading nose
          centered on the hinge axis so rotating up to +/-24 deg never intersects
          the main wing.
        - Spanwise clearance gaps (`0.045 m`) separate adjacent moving panels so
          differential deflection never clips neighboring surfaces or wing root.
        - Realistic, crisp deflection angles (max +/-16 deg roll, +/-13 deg pitch).
        """
        for s in (-1, 1):
            pivot = 1.0 - flap_frac

            def interp_st(a, b, u):
                return (
                    a[0] + (b[0] - a[0]) * u,
                    a[1] + (b[1] - a[1]) * u,
                    a[2] + (b[2] - a[2]) * u,
                )

            def station(x, le, te, t, face, nose_round=1.0):
                chord = te - le
                height = min(.28, max(.072, chord * thickness_ratio))
                mid = y_root + (x - planform[0][0]) * dihedral + .026 * chord * t * (1 - t)
                thick = naca_thickness(t, height) * nose_round
                inset = .008 if abs(t - .145) < 1e-4 else 0.0
                return (s * x, mid + face * max(.006, thick - inset), le + chord * t)

            def section(st, ts, rounds=None):
                if rounds is None:
                    rounds = [1.0] * len(ts)
                top = [station(*st, t, 1, r) for t, r in zip(ts, rounds)]
                bot = [station(*st, t, -1, r) for t, r in zip(reversed(ts), reversed(rounds))]
                return top + bot

            def sweep():
                return ((s * 2.9, .42, 2.2), (0, 1, 0), (0, 0, 0, -46 * s))

            tomcat = self.name == "f14"
            # Main wing box ends slightly ahead of the hinge line to form a clean cove.
            cove_end = pivot if tomcat else (pivot - 0.014)
            ts = [0, .013, .055, .14, .145, .15, .29, .47, .63, cove_end - .010, cove_end]
            paint = [EDGE, SKIN, SKIN, SEAL, SEAL, SKIN, SKIN, SKIN, SKIN, SEAL]
            bands = [EDGE] + paint + [SEAL] + paint[::-1]
            self.shell(
                [section(st, ts) for st in planform],
                [bands] * (len(planform) - 1),
                (SKIN, EDGE),
                sharp=32,
                hinge=sweep() if tomcat else None,
            )

            # Trailing-edge panels: static inboard fillet (i==0), then hinged flaperons/ailerons/elevons.
            for i, (a, b) in enumerate(zip(planform, planform[1:])):
                if tomcat:
                    hinge = sweep()
                    sa, sb = a, b
                    flap_ts = [pivot + .001, pivot + .012, .88, .97, 1.0]
                    flap_rounds = [0.95, 1.0, 1.0, 1.0, 1.0]
                elif i == 0:
                    hinge = None
                    sa, sb = a, b
                    flap_ts = [cove_end + .002, pivot + .012, .88, .97, 1.0]
                    flap_rounds = [0.95, 1.0, 1.0, 1.0, 1.0]
                else:
                    span = max(0.25, b[0] - a[0])
                    u0 = min(0.08, 0.045 / span)
                    u1 = 1.0 - min(0.08, 0.045 / span)
                    sa = interp_st(a, b, u0)
                    sb = interp_st(a, b, u1)
                    p0 = np.array(station(*sa, pivot, 0), dtype=np.float32)
                    p1 = np.array(station(*sb, pivot, 0), dtype=np.float32)
                    outer = (i == len(planform) - 2)
                    if elevon:
                        moves = (-13, -10 * s, 0, 10)
                    elif outer:
                        moves = (0, -16 * s, 0, 8)
                    else:
                        moves = (0, -9 * s, 0, 14)
                    hinge = (p0, (p1 - p0) * s, moves)
                    # Rounded leading nose cleanly behind cove_end so deflection never clips main wing.
                    flap_ts = [pivot + .012, pivot + .026, .88, .97, 1.0]
                    flap_rounds = [0.62, 0.96, 1.0, 1.0, 1.0]

                self.shell(
                    [section(st, flap_ts, flap_rounds) for st in (sa, sb)],
                    [[SEAL, SEAL, SKIN, SKIN, SKIN, EDGE, SKIN, SKIN, SKIN, SEAL]],
                    (EDGE, EDGE),
                    hinge=hinge,
                )

            tip, le, te = planform[-1]
            if self.name not in ("f16", "gripen", "typhoon", "rafale", "su35"):
                center = station(tip, le, te, .12, 0)
                self.fairing(center[0], center[1], le + .02, le + .32, .049, .043, NAV, 8)
                if tomcat:
                    part = self.submeshes[-1]
                    for key, value in zip(("hinge", "axis", "moves"), sweep()):
                        part[key][:] = value

    def add_tailplanes(self, pts, y_base=-0.14, thickness=0.11, canard=False, root_clear=0.10):
        """All-moving stabilators or canards with root clearance, actuator spindle,
        clipped inboard corners, and realistic zero-clipping deflection angles."""
        x0_raw, le0, te0 = pts[0]
        x1, le1, te1 = pts[-1]
        x0 = x0_raw + root_clear
        cut = {
            "su35": (.52, 1.28), "su57": (.52, 1.20), "mig29": (.36, 1.05),
            "f14": (.44, 1.18), "f22": (.38, 1.62), "f35": (.32, .80),
            "mig31": (.32, .85), "f16": (.24, .55),
        }.get(self.name)
        if canard:
            cut = None

        # Slight leading-edge inboard chamfer so pitching never swings into fuselage/intake.
        le_cut = 0.22 if canard else 0.16
        stations = [(x0, y_base, le0 + le_cut, te0 - (cut[1] if cut else (0.18 if canard else 0.14)), thickness)]
        if cut:
            stations.append((x0 + cut[0], y_base - .01, le0 + .28, te0, thickness))
        elif canard:
            stations.append((x0 + 0.22, y_base + .01, le0 + 0.18, te0, thickness * 0.92))
        stations.append((x1, y_base + (.04 if canard else -.04), le1, te1, thickness * .52))

        pivot_z = 0.44 * le0 + 0.56 * te0 if canard else 0.48 * le0 + 0.52 * te0
        pivot_x = x0

        # Static cylindrical actuator spindle bridging fuselage to root of stabilator/canard.
        for s in (-1, 1):
            sp_r = thickness * 0.52
            self.add_loft(
                [
                    (pivot_z - sp_r * 1.4, y_base, sp_r * 0.9, sp_r * 0.7),
                    (pivot_z, y_base, sp_r * 1.15, sp_r * 0.85),
                    (pivot_z + sp_r * 1.4, y_base, sp_r * 0.9, sp_r * 0.7),
                ],
                x_offset=s * (x0_raw + root_clear * 0.45),
                sides=8,
                mat_id=EDGE,
                subdiv=0,
                sharp_deg=45.0,
            )

        def make_hinge(s):
            mv = [16.0, 0.0, 0.0, -14.0] if canard else [-15.0, -6.0 * s, 0.0, 0.0]
            return (
                np.array([s * pivot_x, y_base, pivot_z], dtype=np.float32),
                np.array([1.0, 0.0, 0.0], dtype=np.float32),
                mv,
            )

        self.add_airfoil_wing(stations, mirror=True, camber=0.0, hinge_info=make_hinge, chord_pts=5)

    def add_vertical_fins(self, root, tip, rudder_frac=0.30, mirror=True, movable=True, all_moving=False):
        """Vertical tail fins with physical hinge gaps, root/tip clearances, and
        realistic deflection limits so rudders and all-moving fins never clip."""
        sides_list = (-1, 1) if mirror else (1,)
        for s in sides_list:
            x0, y0, le0, te0, ht0 = root
            x1, y1, le1, te1, ht1 = tip
            h0 = le0 + (1.0 - rudder_frac) * (te0 - le0)
            h1 = le1 + (1.0 - rudder_frac) * (te1 - le1)

            def build_vsurf(st_list, hinge_tuple, mat=SKIN):
                bm = bmesh.new()
                crease_layer = bm.edges.layers.float.new("crease_edge")
                chord_pts = 5
                ts = [0.5 * (1.0 - math.cos(math.pi * i / chord_pts)) for i in range(chord_pts + 1)]
                dx = s * (st_list[-1][0] - st_list[0][0])
                dy = st_list[-1][1] - st_list[0][1]
                span_len = max(1e-4, math.hypot(dx, dy))
                nx, ny = dy / span_len, -dx / span_len

                rings = []
                for x, y, zle, zte, ht in st_list:
                    chord = zte - zle
                    pts = []
                    for t in ts:
                        th = naca_thickness(t, ht)
                        pts.append((s * x + nx * th, y + ny * th, zle + t * chord))
                    for i in range(chord_pts - 1, 0, -1):
                        t = ts[i]
                        th = naca_thickness(t, ht)
                        pts.append((s * x - nx * th, y - ny * th, zle + t * chord))
                    rings.append([bm.verts.new(p) for p in pts])

                nring = len(rings[0])
                for r0, r1 in zip(rings, rings[1:]):
                    for j in range(nring):
                        jn = (j + 1) % nring
                        bm.faces.new((r0[j], r1[j], r1[jn], r0[jn]))
                for ring, rev in ((rings[0], True), (rings[-1], False)):
                    c = sum((v.co for v in ring), Vector((0, 0, 0))) / nring
                    cv = bm.verts.new(c)
                    for j in range(nring):
                        jn = (j + 1) % nring
                        bm.faces.new((cv, ring[jn], ring[j]) if rev else (cv, ring[j], ring[jn]))
                    for j in range(nring):
                        jn = (j + 1) % nring
                        e = bm.edges.get((ring[j], ring[jn]))
                        if e is not None:
                            e[crease_layer] = 1.0
                            e.smooth = False
                for r0, r1 in zip(rings, rings[1:]):
                    e = bm.edges.get((r0[chord_pts], r1[chord_pts]))
                    if e is not None:
                        e[crease_layer] = 1.0
                        e.smooth = False

                h_pt, h_ax, h_mv = hinge_tuple
                self._finish_bmesh(bm, mat_id=mat, subdiv=0, sharp_deg=42.0, hinge=h_pt, axis=h_ax, moves=h_mv)

            if all_moving:
                # Elevate root slightly above tailboom deck + add static spindle pedestal.
                y_lift = y0 + 0.06
                x_lift = x0 + (x1 - x0) * (0.06 / max(0.3, abs(y1 - y0)))
                pivot_z = le0 + 0.46 * (te0 - le0)
                self.fairing(s * x0, y0 + 0.02, pivot_z - 0.55, pivot_z + 0.55, ht0 * 1.15, 0.11, EDGE, 8)
                pivot = (s * x_lift, y_lift, pivot_z)
                axis = (s * (x1 - x_lift), y1 - y_lift, 0.0)
                build_vsurf([(x_lift, y_lift, le0 + 0.08, te0 - 0.08, ht0), tip], (pivot, axis, (0, 0, 12, 10 * s)))
                continue

            # Fixed vertical stabilizer stops slightly ahead of the hinge line to form a cove.
            cove_gap = 0.032 if movable else 0.0
            build_vsurf(
                [(x0, y0, le0, h0 - cove_gap, ht0), (x1, y1, le1, h1 - cove_gap, ht1)],
                ((0, 0, 0), (0, 0, 0), (0, 0, 0, 0)),
            )
            if movable:
                # Inset rudder root & tip slightly so it never clips fuselage dorsal fairing or fin tip pod.
                u0, u1 = 0.07, 0.93
                rx0 = x0 + (x1 - x0) * u0
                ry0 = y0 + (y1 - y0) * u0
                rh0 = h0 + (h1 - h0) * u0
                rte0 = te0 + (te1 - te0) * u0
                rht0 = (ht0 + (ht1 - ht0) * u0) * 0.55

                rx1 = x0 + (x1 - x0) * u1
                ry1 = y0 + (y1 - y0) * u1
                rh1 = h0 + (h1 - h0) * u1
                rte1 = te0 + (te1 - te0) * u1
                rht1 = (ht0 + (ht1 - ht0) * u1) * 0.55

                p0 = np.array([s * rx0, ry0, rh0], dtype=np.float32)
                p1 = np.array([s * rx1, ry1, rh1], dtype=np.float32)
                brake = 12.0 * s if mirror else 0.0
                rud_hinge = (p0, p1 - p0, [0.0, 0.0, 18.0, brake])
                build_vsurf(
                    [(rx0, ry0, rh0 + 0.025, rte0, rht0), (rx1, ry1, rh1 + 0.025, rte1, rht1)],
                    rud_hinge,
                )
            else:
                build_vsurf(
                    [(x0, y0, h0, te0, ht0 * 0.55), (x1, y1, h1, te1, ht1 * 0.55)],
                    ((0, 0, 0), (0, 0, 0), (0, 0, 0, 0)),
                )

    def add_airbrake(self, z_hinge, z_rear, y_top, w_front, w_rear, thick=0.045, max_deg=36.0, x_offset=0.0, mirror=False):
        """Dedicated hinged dorsal spine (or twin split tail) airbrake panel.

        Opens cleanly upward (+Y) around its forward hinge edge when `controls.w`
        (airbrake) is active, revealing a dark recessed actuator bay underneath.
        """
        sides = (-1, 1) if mirror else (1,)
        for s in sides:
            cx = s * x_offset
            # Dark recessed actuator bay flush on spine.
            self.add_loft(
                [
                    (z_hinge + 0.04, y_top - 0.02, w_front * 0.90, 0.025, 0.025),
                    (z_rear - 0.04, y_top - 0.02, w_rear * 0.90, 0.025, 0.025),
                ],
                x_offset=cx, sides=8, shape_top=0.35, shape_bot=0.35, mat_id=SEAL, subdiv=0, sharp_deg=30,
            )
            # Hinged airbrake door (rotates rear edge UP: axis = (-1, 0, 0), (-1,0,0) x (0,0,+1) = (0,+1,0)).
            z_mid = 0.5 * (z_hinge + z_rear)
            w_mid = 0.5 * (w_front + w_rear)
            self.add_loft(
                [
                    (z_hinge, y_top + 0.015, w_front * 0.95, thick * 0.65, thick * 0.35),
                    (z_mid, y_top + 0.022, w_mid, thick * 0.75, thick * 0.35),
                    (z_rear, y_top + 0.012, w_rear * 0.92, thick * 0.55, thick * 0.30),
                ],
                x_offset=cx,
                sides=10,
                shape_top=0.35,
                shape_bot=0.35,
                mat_id=SKIN,
                subdiv=0,
                sharp_deg=28,
                hinge=(cx, y_top + 0.015, z_hinge),
                axis=(-1.0, 0.0, 0.0),
                moves=(0.0, 0.0, 0.0, max_deg),
            )

    def intake(self, x, stations, shape=.4, rake=.4, sweep=0, lean=0):
        """A rolled lip turns into a dark, recessed duct. Stations are (z, y, w, h)."""
        z, y, w, h = stations[0]
        side = -1 if x < 0 else 1

        def row(z, y, w, h, power, tilt):
            ring = []
            for i in range(24):
                a = math.tau * i / 24
                def power_of(c):
                    return math.copysign(abs(c) ** power, c)
                u, v = power_of(math.cos(a)), power_of(math.sin(a))
                if self.name == "f16":
                    v = v * (.63 if v > 0 else 1) - .21 * u * u
                if self.name == "f35":
                    u += .25 * max(0, -u) * (1 - v * v) * tilt
                ring.append((
                    x + side * (u * w + lean * h * v * tilt),
                    y + h * v,
                    z + tilt * (sweep * u * w - rake * v * h),
                ))
            return ring

        rings = [
            row(z + dz, y, w * r, h * r, shape, tilt)
            for dz, r, tilt in [(.65, .71, .64), (.16, .84, 1), (.018, .86, 1), (0, .93, 1), (.035, 1, 1)]
        ]
        for i, (z, y, w, h) in enumerate(stations[1:], 1):
            t = (i - 1) / max(1, len(stations) - 2)
            rings.append(row(z, y, w, h, shape + (1 - shape) * t, 1 - t))
        self.shell(rings, [BLACK, SEAL, EDGE, SKIN] + [SKIN] * (len(stations) - 1), (BLACK, SKIN), sharp=44)

    def add_petal_nozzle(self, x, y_off, z_end, radius, petals=14, sawtooth=0.0, expand_deg=10.0):
        """Variable-area convergent-divergent fighter engine nozzle!

        - Static titanium collar + recessed glowing inner afterburner core (BLACK,
          raytraced by model.wgsl).
        - `petals` individual 3D articulated overlapping titanium petals (METAL),
          each hinged at the forward actuator ring around a tangent axis so the
          nozzle physically constricts at idle and flares wide open in afterburner!
        """
        # 1. Static outer shroud collar & recessed inner afterburner core.
        shroud_rings = []
        n_ring = max(24, petals * 2)
        for dz, r in [
            (-1.38, radius + .13), (-1.14, radius + .16), (-1.08, radius + .13),
            (-0.92, radius + .14), (-0.86, radius + .11), (-0.78, radius - .03),
            (-0.46, radius - .06),
        ]:
            shroud_rings.append([
                (x + r * math.cos(math.tau * j / n_ring), y_off + r * math.sin(math.tau * j / n_ring), z_end + dz)
                for j in range(n_ring)
            ])
        self.shell(
            shroud_rings,
            [METAL, SEAL, METAL, METAL, SEAL, BLACK],
            (METAL, BLACK),
            sharp=28,
        )

        # 2. Individual articulated variable-area nozzle petals!
        # Hinge sits at z_hinge = z_end - 0.88; trailing edge at z_end.
        z_hinge = z_end - 0.88
        r_hinge = radius + 0.135
        half_ang = (math.tau / petals) * 0.485  # slight overlap/gap for crisp turkey-feather look

        for k in range(petals):
            a_mid = math.tau * k / petals
            ca, sa = math.cos(a_mid), math.sin(a_mid)
            # Tangent axis: axis x (0,0,+1) = (+cos(a), +sin(a), 0) = radial OUTWARD!
            h_pt = (x + r_hinge * ca, y_off + r_hinge * sa, z_hinge)
            h_ax = (-sa, ca, 0.0)

            bm = bmesh.new()
            # Build a tapered, slightly curved 3D turkey-feather petal with thickness.
            # Stations along petal length (from hinge to tip).
            petal_rings = []
            for frac, r_out, r_in, w_scale, dz_tooth in [
                (0.00, r_hinge + 0.005, r_hinge - 0.045, 0.96, 0.0),
                (0.35, radius + 0.095, radius + 0.045, 0.94, 0.0),
                (0.75, radius + 0.035, radius - 0.018, 0.88, 0.15 * sawtooth),
                (1.00, radius - 0.005, radius - 0.048, 0.78 if sawtooth > 0 else 0.84, sawtooth),
            ]:
                z_base = z_hinge + frac * (z_end - z_hinge)
                a0 = a_mid - half_ang * w_scale
                a1 = a_mid + half_ang * w_scale
                # Outer left, outer mid (sawtooth peak), outer right, inner right, inner mid, inner left
                pts = [
                    (x + r_out * math.cos(a0), y_off + r_out * math.sin(a0), z_base - 0.35 * dz_tooth),
                    (x + (r_out + 0.010) * ca, y_off + (r_out + 0.010) * sa, z_base + dz_tooth),
                    (x + r_out * math.cos(a1), y_off + r_out * math.sin(a1), z_base - 0.35 * dz_tooth),
                    (x + r_in * math.cos(a1), y_off + r_in * math.sin(a1), z_base - 0.35 * dz_tooth),
                    (x + (r_in + 0.005) * ca, y_off + (r_in + 0.005) * sa, z_base + dz_tooth),
                    (x + r_in * math.cos(a0), y_off + r_in * math.sin(a0), z_base - 0.35 * dz_tooth),
                ]
                petal_rings.append([bm.verts.new(p) for p in pts])

            for r0, r1 in zip(petal_rings, petal_rings[1:]):
                for j in range(6):
                    jn = (j + 1) % 6
                    bm.faces.new((r0[j], r0[jn], r1[jn], r1[j]))
            bm.faces.new(list(reversed(petal_rings[0])))
            bm.faces.new(petal_rings[-1])

            self._finish_bmesh(
                bm,
                mat_id=METAL,
                subdiv=0,
                sharp_deg=26.0,
                hinge=h_pt,
                axis=h_ax,
                moves=(0.0, 0.0, 0.0, 0.0),
                nozzle_deg=expand_deg,
            )

    def add_2d_tvc_nozzle(self, x, y_off, z_end, half_w=0.78, half_h=0.40, expand_deg=9.0, pitch_deg=14.0):
        """F-22 style 2D rectangular stealth thrust-vectoring convergent-divergent nozzle.

        - Static stealth side cheeks + recessed glowing inner core (BLACK).
        - Articulated upper & lower chevron paddles that BOTH open/close with
          afterburner (`nozzle_deg`) AND deflect together in pitch (`moves.x`)!
        """
        # 1. Static outer housing + recessed hot core.
        def rect_ring(z, w, h, tooth=0.0):
            return [
                (x + u * w, y_off + v * h, z - tooth * abs(u))
                for u, v in [
                    (-1, -.82), (-.92, -1), (0, -1), (.92, -1), (1, -.82),
                    (1, .82), (.92, 1), (0, 1), (-.92, 1), (-1, .82),
                ]
            ]

        self.shell(
            [
                rect_ring(z_end - 1.82, half_w + 0.10, half_h + 0.15),
                rect_ring(z_end - 1.00, half_w + 0.07, half_h + 0.11),
                rect_ring(z_end - 0.94, half_w + 0.06, half_h + 0.08),
                rect_ring(z_end - 0.88, half_w + 0.04, half_h + 0.06),
                rect_ring(z_end - 0.56, half_w - 0.08, half_h - 0.05),
            ],
            [METAL, SEAL, EDGE, BLACK],
            (METAL, BLACK),
            sharp=18,
        )

        # Static stealth side cheeks framing the moving upper/lower paddles.
        for side in (-1, 1):
            cx = x + side * (half_w + 0.01)
            self.add_loft(
                [
                    (z_end - 0.96, y_off, 0.06, half_h + 0.09),
                    (z_end - 0.30, y_off, 0.055, half_h + 0.04),
                    (z_end - 0.04, y_off, 0.04, half_h - 0.04),
                ],
                x_offset=cx, sides=8, shape_top=0.30, shape_bot=0.30, mat_id=METAL, subdiv=0, sharp_deg=20,
            )

        # 2. Upper & lower variable-area + pitch-TVC chevron paddles!
        z_hinge = z_end - 0.92
        w_pad = half_w - 0.06
        for sign_y in (1.0, -1.0):
            # sign_y = +1 -> upper paddle: axis (-1,0,0), +deg moves rear UP (+Y)
            # sign_y = -1 -> lower paddle: axis (+1,0,0), +deg moves rear DOWN (-Y)
            y_h = y_off + sign_y * (half_h + 0.04)
            h_pt = (x, y_h, z_hinge)
            h_ax = (-sign_y, 0.0, 0.0)
            # Both paddles vector UP on nose-up pitch (controls.x > 0):
            # upper (+1) needs +pitch_deg, lower (-1) needs -pitch_deg!
            mv = (sign_y * pitch_deg, 0.0, 0.0, 0.0)

            bm = bmesh.new()
            paddle_rings = []
            for frac, dy_out, dy_in, w_f, tooth in [
                (0.00, 0.025, -0.045, 1.00, 0.0),
                (0.55, -0.010, -0.075, 0.98, 0.07),
                (1.00, -0.045, -0.100, 0.94, 0.15),
            ]:
                zb = z_hinge + frac * (z_end - z_hinge)
                ww = w_pad * w_f
                yo = y_h + sign_y * dy_out
                yi = y_h + sign_y * dy_in
                pts = [
                    (x - ww, yo, zb - tooth),
                    (x, yo, zb + tooth * 0.4),
                    (x + ww, yo, zb - tooth),
                    (x + ww, yi, zb - tooth),
                    (x, yi, zb + tooth * 0.4),
                    (x - ww, yi, zb - tooth),
                ]
                if sign_y < 0:
                    pts = list(reversed(pts))
                paddle_rings.append([bm.verts.new(p) for p in pts])

            for r0, r1 in zip(paddle_rings, paddle_rings[1:]):
                for j in range(6):
                    jn = (j + 1) % 6
                    bm.faces.new((r0[j], r0[jn], r1[jn], r1[j]))
            bm.faces.new(list(reversed(paddle_rings[0])))
            bm.faces.new(paddle_rings[-1])

            self._finish_bmesh(
                bm,
                mat_id=METAL,
                subdiv=0,
                sharp_deg=20.0,
                hinge=h_pt,
                axis=h_ax,
                moves=mv,
                nozzle_deg=expand_deg,
            )

    def add_round_nozzles(self, x_off, y_off, z_end, radius, z_intake, y_intake, w_intake, h_intake,
                          intake_shape=.45, intake_rake=.48, petals=14, sweep=0, lean=0,
                          sawtooth=0.0, expand_deg=10.0):
        for side in (-1, 1):
            x = x_off * side
            self.intake(
                x,
                [
                    (z_intake, y_intake, w_intake, h_intake),
                    (z_intake + .55, y_intake, w_intake * 1.04, h_intake * 1.04),
                    (z_intake * .15 + .8, y_off, radius + .28, radius + .25),
                    (z_end - 3.1, y_off, radius + .25, radius + .22),
                    (z_end - 1.85, y_off, radius + .20, radius + .19),
                    (z_end - 1.21, y_off, radius + .14, radius + .14),
                ],
                intake_shape, intake_rake, sweep, lean,
            )
            self.add_petal_nozzle(x, y_off, z_end, radius, petals=petals, sawtooth=sawtooth, expand_deg=expand_deg)

    def build(self):
        # Cut each solid separately. A common cap across unrelated parts
        # bridged gaps between nacelles, wings and moving control surfaces.
        return merge_parts([apply_structural_cuts(PLANES.index(self.name), part) for part in self.submeshes])


# ---------------------------------------------------------------------------
# Exact plane slicing + inset internal structural bulkhead caps
# ---------------------------------------------------------------------------

def clip_poly_plane(poly, axis_idx, plane_val):
    d = poly[:, axis_idx] - plane_val
    lo, hi, crosses = [], [], []
    n = len(poly)
    for i in range(n):
        j = (i + 1) % n
        di, dj = d[i], d[j]
        if di <= 0.0:
            lo.append(poly[i])
        if di >= 0.0:
            hi.append(poly[i])
        if (di < 0.0 and dj > 0.0) or (di > 0.0 and dj < 0.0):
            t = di / (di - dj)
            mid = poly[i] + (poly[j] - poly[i]) * t
            mid[axis_idx] = plane_val
            lo.append(mid)
            hi.append(mid)
            crosses.append(mid[:3].copy())
    return (
        np.array(lo, dtype=np.float32) if len(lo) >= 3 else None,
        np.array(hi, dtype=np.float32) if len(hi) >= 3 else None,
        crosses,
    )


def slice_by_plane(model, axis_idx, plane_val, region_mask=None, add_caps=True, cap_mat=METAL):
    v, n, m = model["v"], model["n"], model["m"]
    hinge, axis, moves = model["hinge"], model["axis"], model["moves"]
    nozzle_deg = model["nozzle_deg"]

    cmin = v[:, :, axis_idx].min(axis=1)
    cmax = v[:, :, axis_idx].max(axis=1)
    straddle = (cmin < plane_val - 1e-4) & (cmax > plane_val + 1e-4)
    if region_mask is not None:
        straddle &= region_mask

    if not np.any(straddle):
        return model

    keep_idx = ~straddle
    out_v = [v[keep_idx]]
    out_n = [n[keep_idx]]
    out_m = [m[keep_idx]]
    out_h = [hinge[keep_idx]]
    out_nd = [nozzle_deg[keep_idx]]
    out_ax = [axis[keep_idx]]
    out_mv = [moves[keep_idx]]

    cut_segments = []
    for i in np.flatnonzero(straddle):
        poly = np.concatenate([v[i], n[i]], axis=1)
        lo, hi, crosses = clip_poly_plane(poly, axis_idx, plane_val)
        if len(crosses) == 2:
            cut_segments.append((crosses[0], crosses[1], hinge[i], nozzle_deg[i], axis[i], moves[i]))
        for sub in (lo, hi):
            if sub is None:
                continue
            for k in range(1, len(sub) - 1):
                tri = sub[[0, k, k + 1]]
                area = np.linalg.norm(np.cross(tri[1, :3] - tri[0, :3], tri[2, :3] - tri[0, :3]))
                if area < 1e-6:
                    continue
                out_v.append(tri[None, :, :3])
                out_n.append(tri[None, :, 3:])
                out_m.append(m[i:i + 1])
                out_h.append(hinge[i:i + 1])
                out_nd.append(nozzle_deg[i:i + 1])
                out_ax.append(axis[i:i + 1])
                out_mv.append(moves[i:i + 1])

    if add_caps and len(cut_segments) >= 3:
        pts = np.array([s[0] for s in cut_segments] + [s[1] for s in cut_segments], dtype=np.float32)
        center = pts.mean(axis=0)
        ref_h, ref_nd, ref_ax, ref_mv = cut_segments[0][2], cut_segments[0][3], cut_segments[0][4], cut_segments[0][5]
        moving_segs = [s for s in cut_segments if np.any(s[5] != 0) or abs(s[3]) > 1e-4]
        if len(moving_segs) > len(cut_segments) // 2:
            ref_h, ref_nd, ref_ax, ref_mv = moving_segs[0][2], moving_segs[0][3], moving_segs[0][4], moving_segs[0][5]

        normal_vec = np.zeros(3, dtype=np.float32)
        normal_vec[axis_idx] = 1.0
        inset = 0.018
        shrink = 0.90

        cap_v, cap_n = [], []
        for p0, p1, _, _, _, _ in cut_segments:
            q0 = center + (p0 - center) * shrink
            q1 = center + (p1 - center) * shrink
            if np.linalg.norm(np.cross(q0 - center, q1 - center)) < 1e-4:
                continue
            shift_neg = -normal_vec * inset
            cap_v.append(np.stack([center + shift_neg, q0 + shift_neg, q1 + shift_neg], axis=0))
            cap_n.append(np.tile(normal_vec, (3, 1)))
            shift_pos = normal_vec * inset
            cap_v.append(np.stack([center + shift_pos, q1 + shift_pos, q0 + shift_pos], axis=0))
            cap_n.append(np.tile(-normal_vec, (3, 1)))

        if cap_v:
            cv = np.array(cap_v, dtype=np.float32)
            cn = np.array(cap_n, dtype=np.float32)
            k = len(cv)
            out_v.append(cv)
            out_n.append(cn)
            out_m.append(np.full(k, cap_mat, dtype=np.int16))
            out_h.append(np.tile(ref_h, (k, 1)))
            out_nd.append(np.full(k, ref_nd, dtype=np.float32))
            out_ax.append(np.tile(ref_ax, (k, 1)))
            out_mv.append(np.tile(ref_mv, (k, 1)))

    return {
        "v": np.concatenate(out_v, axis=0),
        "n": np.concatenate(out_n, axis=0),
        "m": np.concatenate(out_m, axis=0),
        "hinge": np.concatenate(out_h, axis=0),
        "nozzle_deg": np.concatenate(out_nd, axis=0),
        "axis": np.concatenate(out_ax, axis=0),
        "moves": np.concatenate(out_mv, axis=0),
    }


def apply_structural_cuts(plane_idx, model):
    nose_z, wing_root_x, wing_outer_x, fin_y, fin_z, stab_z, twin_fins, canards = BREAK_PLANES[plane_idx]

    c = model["v"].mean(axis=1)
    nose_region = np.abs(c[:, 0]) < wing_root_x + 0.6
    if canards:
        nose_region &= c[:, 2] > stab_z - 0.1
    model = slice_by_plane(model, 2, nose_z, region_mask=nose_region, add_caps=True, cap_mat=METAL)

    for s in (-1.0, 1.0):
        c = model["v"].mean(axis=1)
        wing_region = (c[:, 1] < fin_y + 0.4)
        if not canards:
            wing_region &= c[:, 2] < stab_z + 0.15
        model = slice_by_plane(model, 0, s * wing_outer_x, region_mask=wing_region, add_caps=True, cap_mat=METAL)

    for s in (-1.0, 1.0):
        c = model["v"].mean(axis=1)
        root_region = (c[:, 2] > nose_z - 0.1) & (c[:, 1] < fin_y + 0.25)
        if not canards:
            root_region &= c[:, 2] < stab_z + 0.15
        model = slice_by_plane(model, 0, s * wing_root_x, region_mask=root_region, add_caps=True, cap_mat=METAL)

    if twin_fins:
        for side_mask in (lambda x: x < -0.25, lambda x: x > 0.25):
            c = model["v"].mean(axis=1)
            fin_region = (c[:, 2] > fin_z - 0.2) & side_mask(c[:, 0])
            model = slice_by_plane(model, 1, fin_y, region_mask=fin_region, add_caps=False)
    else:
        c = model["v"].mean(axis=1)
        fin_region = (c[:, 2] > fin_z - 0.2) & (np.abs(c[:, 0]) < 0.9)
        model = slice_by_plane(model, 1, fin_y, region_mask=fin_region, add_caps=False)
        c = model["v"].mean(axis=1)
        upper_region = (c[:, 2] > fin_z - 0.2) & (np.abs(c[:, 0]) < 0.9)
        model = slice_by_plane(model, 1, fin_y + 0.75, region_mask=upper_region, add_caps=False)

    return model
