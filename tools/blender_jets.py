"""High-detail Blender 5.3 aircraft builder, refiner & structural slicer for Mumina Dogfight.

Run with:
    blender --background --python tools/blender_jets.py -- <source_models.bin> <out_models.bin>

Roster (12 aircraft + carrier):
  0: f16     (NEW — custom sculpted in Blender, replaces F-15)
  1: f14     (imported from orig index 1, refined in Blender)
  2: typhoon (imported from orig index 2, refined in Blender)
  3: rafale  (imported from orig index 3, refined in Blender)
  4: f35     (NEW — custom sculpted in Blender, replaces F-4)
  5: mig29   (imported from orig index 5, refined in Blender)
  6: gripen  (NEW — custom sculpted in Blender, replaces MiG-21)
  7: j20     (imported from orig index 7, refined in Blender)
  8: f22     (rebuilt from scratch in Blender)
  9: mig31   (rebuilt from scratch in Blender)
 10: su35    (rebuilt from scratch in Blender)
 11: su57    (rebuilt from scratch in Blender)
"""
import math
import struct
import sys
from pathlib import Path

import bpy
import bmesh
import numpy as np
from mathutils import Vector

# Game coordinate convention: +X right, +Y up, -Z forward (nose at -Z, nozzles at +Z).
SKIN, METAL, BLACK, GLASS, RED = 0, 1, 2, 3, 4

PLANES = [
    "f16", "f14", "typhoon", "rafale", "f35", "mig29",
    "gripen", "j20", "f22", "mig31", "su35", "su57",
]

# Source index in models_orig.bin for the 5 imported jets
ORIG_INDEX = {
    "f14": 1,
    "typhoon": 2,
    "rafale": 3,
    "mig29": 5,
    "j20": 7,
}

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
        axis = arr["axis"][:, :3].astype(np.float32) / 127.0
        moves = arr["moves"].astype(np.float32)
        parsed.append({
            "scale": scale,
            "v": v.reshape(-1, 3, 3),
            "n": n.reshape(-1, 3, 3),
            "m": m.reshape(-1, 3)[:, 0],
            "hinge": hinge.reshape(-1, 3, 3)[:, 0],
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
    ax_len = np.linalg.norm(axis3, axis=1, keepdims=True)
    axis3 = np.where(ax_len > 1e-6, axis3 / np.maximum(ax_len, 1e-6), 0.0)
    rec["hinge"][:, :3] = np.clip(np.round(hinge3 / scale * 32767.0), -32767, 32767).astype(np.int16)
    rec["axis"][:, :3] = np.clip(np.round(axis3 * 127.0), -127, 127).astype(np.int8)
    rec["moves"] = np.clip(np.round(moves3), -127, 127).astype(np.int8)
    return struct.pack("<fI", scale, corners) + rec.tobytes()


# ---------------------------------------------------------------------------
# Blender mesh refinement helpers
# ---------------------------------------------------------------------------

def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def extract_evaluated_triangles(obj, mat_id, hinge, axis, moves):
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

    eval_obj.to_mesh_clear()
    if ntris == 0:
        return None

    return {
        "v": v_out.astype(np.float32),
        "n": n_out.astype(np.float32),
        "m": np.full(ntris, mat_id, dtype=np.int16),
        "hinge": np.tile(np.asarray(hinge, dtype=np.float32), (ntris, 1)),
        "axis": np.tile(np.asarray(axis, dtype=np.float32), (ntris, 1)),
        "moves": np.tile(np.asarray(moves, dtype=np.float32), (ntris, 1)),
    }


def merge_parts(parts):
    parts = [p for p in parts if p is not None and len(p["v"]) > 0]
    return {k: np.concatenate([p[k] for p in parts], axis=0) for k in ("v", "n", "m", "hinge", "axis", "moves")}


def refine_submesh_in_blender(
    tris,
    mat_id,
    hinge,
    axis,
    moves,
    subdiv_levels=1,
    sharp_deg=34.0,
    crease_deg=32.0,
    weld_dist=0.004,
):
    """Clean topology, crease sharp aerodynamic edges, Catmull-Clark subdivide smoothly,
    and compute face-area weighted split normals."""
    clear_scene()
    ntris = len(tris)
    if ntris == 0:
        return None

    me = bpy.data.meshes.new("part")
    verts = tris.reshape(-1, 3).tolist()
    faces = [(i * 3, i * 3 + 1, i * 3 + 2) for i in range(ntris)]
    me.from_pydata(verts, [], faces)

    bm = bmesh.new()
    bm.from_mesh(me)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=weld_dist)
    bmesh.ops.dissolve_degenerate(bm, dist=1e-4, edges=bm.edges)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)

    # Protect open shells from accidentally flipping orientation
    orig_n = np.cross(tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0])
    orig_len = np.linalg.norm(orig_n, axis=1, keepdims=True)
    orig_n = orig_n / np.maximum(orig_len, 1e-8)
    orig_c = tris.mean(axis=1)

    all_faces = list(bm.faces)
    if all_faces:
        step = max(1, len(all_faces) // 64)
        dots = []
        for f in all_faces[::step]:
            fc = np.array(f.calc_center_median())
            fn = np.array(f.normal)
            idx = int(np.argmin(np.sum((orig_c - fc) ** 2, axis=1)))
            dots.append(float(np.dot(fn, orig_n[idx])))
        if dots and np.median(dots) < -0.2:
            for f in bm.faces:
                f.normal_flip()

    bmesh.ops.join_triangles(
        bm,
        faces=bm.faces,
        angle_face_threshold=math.radians(34.0),
        angle_shape_threshold=math.radians(40.0),
        cmp_seam=False,
        cmp_sharp=False,
        cmp_uvs=False,
        cmp_vcols=False,
        cmp_materials=False,
    )

    crease_layer = bm.edges.layers.float.new("crease_edge")
    crease_rad = math.radians(crease_deg)
    sharp_rad = math.radians(sharp_deg)
    for e in bm.edges:
        if len(e.link_faces) < 2:
            e[crease_layer] = 1.0
            e.smooth = False
        else:
            ang = e.calc_face_angle(0.0)
            if ang >= crease_rad:
                e[crease_layer] = 1.0
            elif ang >= crease_rad * 0.72:
                e[crease_layer] = 0.45
            else:
                e[crease_layer] = 0.0
            e.smooth = ang < sharp_rad
    for f in bm.faces:
        f.smooth = True

    bm.to_mesh(me)
    bm.free()

    obj = bpy.data.objects.new("part", me)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj

    if subdiv_levels > 0:
        sub = obj.modifiers.new("Subsurf", "SUBSURF")
        sub.subdivision_type = "CATMULL_CLARK"
        sub.levels = subdiv_levels
        sub.render_levels = subdiv_levels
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

        me2 = bpy.data.meshes.new("part_final")
        bm2.to_mesh(me2)
        bm2.free()
        obj2 = bpy.data.objects.new("part_final", me2)
        bpy.context.scene.collection.objects.link(obj2)
        obj = obj2

    wn = obj.modifiers.new("WeightedNormal", "WEIGHTED_NORMAL")
    wn.mode = "FACE_AREA"
    wn.weight = 65
    wn.keep_sharp = True

    return extract_evaluated_triangles(obj, mat_id, hinge, axis, moves)


def upgrade_imported_jet(name, orig):
    v = orig["v"]
    m = orig["m"]
    hinge = orig["hinge"]
    axis = orig["axis"]
    moves = orig["moves"]

    keys = {}
    for i in range(len(v)):
        is_moving = bool(np.any(moves[i] != 0))
        if is_moving:
            key = (
                int(m[i]),
                tuple(np.round(hinge[i], 2).tolist()),
                tuple(np.round(axis[i], 2).tolist()),
                tuple(np.round(moves[i], 1).tolist()),
            )
        else:
            key = (int(m[i]), None, None, None)
        keys.setdefault(key, []).append(i)

    out_parts = []
    for key, idxs in keys.items():
        mat_id = key[0]
        is_moving = key[1] is not None
        sub_v = v[idxs]
        h = hinge[idxs[0]] if is_moving else np.zeros(3, dtype=np.float32)
        ax = axis[idxs[0]] if is_moving else np.zeros(3, dtype=np.float32)
        mv = moves[idxs[0]] if is_moving else np.zeros(4, dtype=np.float32)

        if mat_id == GLASS:
            part = refine_submesh_in_blender(
                sub_v, mat_id, h, ax, mv,
                subdiv_levels=2, sharp_deg=55.0, crease_deg=55.0, weld_dist=0.008,
            )
        elif mat_id == METAL:
            part = refine_submesh_in_blender(
                sub_v, mat_id, h, ax, mv,
                subdiv_levels=1, sharp_deg=42.0, crease_deg=40.0, weld_dist=0.006,
            )
        elif is_moving:
            part = refine_submesh_in_blender(
                sub_v, mat_id, h, ax, mv,
                subdiv_levels=0, sharp_deg=32.0, crease_deg=30.0, weld_dist=0.004,
            )
        else:
            part = refine_submesh_in_blender(
                sub_v, mat_id, h, ax, mv,
                subdiv_levels=1, sharp_deg=36.0, crease_deg=33.0, weld_dist=0.005,
            )
        if part is not None:
            out_parts.append(part)

    merged = merge_parts(out_parts)

    # Ensure nose hits exact rules length
    cur_nose = float(merged["v"][:, :, 2].min())
    target_nose = TARGET_NOSE[name]
    if abs(cur_nose - target_nose) > 0.02:
        z = merged["v"][:, :, 2]
        mask = z < cur_nose * 0.75
        if np.any(mask):
            z0 = cur_nose * 0.75
            ratio = (target_nose - z0) / (cur_nose - z0)
            merged["v"][:, :, 2] = np.where(mask, z0 + (z - z0) * ratio, z)

    return merged


# ---------------------------------------------------------------------------
# High-detail Blender builder for F-16C, F-35A, JAS 39 Gripen, F-22, MiG-31, Su-35S, Su-57
# ---------------------------------------------------------------------------

def naca_thickness(t, max_t=1.0):
    t = max(0.0, min(1.0, t))
    return max_t * 5.0 * (
        0.2969 * math.sqrt(t)
        - 0.1260 * t
        - 0.3516 * t * t
        + 0.2843 * t * t * t
        - 0.1036 * t * t * t * t
    )


class BlenderJetBuilder:
    def __init__(self, name):
        self.name = name
        self.submeshes = []

    def _finish_bmesh(self, bm, mat_id, subdiv=0, sharp_deg=36.0, crease_deg=34.0,
                      hinge=(0, 0, 0), axis=(0, 0, 0), moves=(0, 0, 0, 0)):
        clear_scene()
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

        wn = obj.modifiers.new("WeightedNormal", "WEIGHTED_NORMAL")
        wn.mode = "FACE_AREA"
        wn.weight = 70
        wn.keep_sharp = True

        part = extract_evaluated_triangles(obj, mat_id, hinge, axis, moves)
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
                ridge = dorsal_ridge * max(0.0, sa) ** 6 if sa > 0 else 0.0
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

        self._finish_bmesh(bm, mat_id=mat_id, subdiv=subdiv, sharp_deg=sharp_deg)

    def add_canopy(self, z_front, y_base, length, width, height, frame_pos=(0.24, 0.72), spine_end=None):
        profile = [
            (0.00, 0.06, 0.05, 0.00),
            (0.08, 0.48, 0.42, 0.02),
            (0.18, 0.78, 0.78, 0.04),
            (0.32, 0.96, 1.00, 0.05),
            (0.48, 1.00, 0.98, 0.04),
            (0.68, 0.86, 0.78, 0.02),
            (0.86, 0.56, 0.44, 0.00),
            (1.00, 0.08, 0.06, -0.02),
        ]
        stations = [
            (z_front + t * length, y_base + dy, width * wf, height * hf, height * 0.18 * hf)
            for t, wf, hf, dy in profile
        ]
        self.add_loft(
            stations, sides=18, shape_top=0.92, shape_bot=0.7,
            mat_id=GLASS, subdiv=1, sharp_deg=60.0,
        )

        for fp in frame_pos:
            wf = 0.92 if 0.25 <= fp <= 0.65 else 0.80
            hf = 0.94 if 0.25 <= fp <= 0.65 else 0.82
            z0 = z_front + (fp - 0.018) * length
            z1 = z_front + (fp + 0.018) * length
            self.add_loft(
                [
                    (z0, y_base + 0.02, width * wf * 1.03, height * hf * 1.02, height * 0.15),
                    (z1, y_base + 0.02, width * wf * 1.03, height * hf * 1.02, height * 0.15),
                ],
                sides=18, shape_top=0.92, shape_bot=0.7,
                mat_id=SKIN, subdiv=0, sharp_deg=45.0,
            )

        sill = [
            (z_front - 0.10, y_base - 0.06, width * 0.28, 0.12, 0.14),
            (z_front + 0.15 * length, y_base - 0.04, width * 0.92, 0.16, 0.18),
            (z_front + 0.45 * length, y_base - 0.03, width * 1.08, 0.18, 0.20),
            (z_front + 0.82 * length, y_base - 0.04, width * 0.88, 0.16, 0.18),
            (z_front + 1.06 * length, y_base - 0.06, width * 0.36, 0.12, 0.14),
        ]
        self.add_loft(sill, sides=14, shape_top=0.85, mat_id=SKIN, subdiv=1, sharp_deg=40.0)

        if spine_end is not None and spine_end > z_front + length:
            z_start = z_front + length * 0.72
            z_mid = 0.5 * (z_start + spine_end)
            self.add_loft(
                [
                    (z_start, y_base + 0.02, width * 0.76, height * 0.62, 0.14),
                    (z_front + length, y_base + 0.04, width * 0.66, height * 0.52, 0.14),
                    (z_mid, y_base + 0.02, width * 0.52, height * 0.34, 0.12),
                    (spine_end, y_base - 0.08, width * 0.18, 0.10, 0.08),
                ],
                sides=14, shape_top=0.88, mat_id=SKIN, subdiv=1, sharp_deg=38.0,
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
        self, planform, y_root=0.0, dihedral=0.0, thickness_ratio=0.045, flap_frac=0.23, elevon=False
    ):
        fixed_stations = []
        for x, z_le, z_te in planform:
            chord = z_te - z_le
            z_hinge = z_te - flap_frac * chord
            y = y_root + (x - planform[0][0]) * dihedral
            ht = max(0.055, min(0.24, chord * thickness_ratio))
            fixed_stations.append((x, y, z_le, z_hinge, ht))
        self.add_airfoil_wing(fixed_stations, mirror=True, camber=0.014, chord_pts=7)

        for i, (a, b) in enumerate(zip(planform, planform[1:])):
            x0, le0, te0 = a
            x1, le1, te1 = b
            h0 = te0 - flap_frac * (te0 - le0)
            h1 = te1 - flap_frac * (te1 - le1)
            y0 = y_root + (x0 - planform[0][0]) * dihedral
            y1 = y_root + (x1 - planform[0][0]) * dihedral
            ht0 = max(0.040, (te0 - le0) * thickness_ratio * 0.48)
            ht1 = max(0.032, (te1 - le1) * thickness_ratio * 0.48)
            seg_stations = [(x0, y0, h0, te0, ht0), (x1, y1, h1, te1, ht1)]

            if i == 0:
                self.add_airfoil_wing(seg_stations, mirror=True, camber=0.0, chord_pts=4)
            else:
                is_outer = (i >= len(planform) - 2)
                def make_hinge(s, x0=x0, y0=y0, h0=h0, x1=x1, y1=y1, h1=h1, is_outer=is_outer, elevon=elevon):
                    p0 = np.array([s * x0, y0, h0], dtype=np.float32)
                    p1 = np.array([s * x1, y1, h1], dtype=np.float32)
                    ax = (p1 - p0) * s
                    if elevon:
                        mv = [-18.0, -18.0 * s, 0.0, 22.0]
                    elif is_outer:
                        mv = [0.0, -24.0 * s, 0.0, 18.0]
                    else:
                        mv = [0.0, -14.0 * s, 0.0, 28.0]
                    return p0, ax, mv
                self.add_airfoil_wing(seg_stations, mirror=True, camber=0.0, hinge_info=make_hinge, chord_pts=4)

    def add_tailplanes(self, pts, y_base=-0.14, thickness=0.11, canard=False):
        stations = [
            (pts[0][0], y_base, pts[0][1], pts[0][2], thickness),
            (pts[1][0], y_base + (0.04 if canard else -0.04), pts[1][1], pts[1][2], thickness * 0.55),
        ]
        pivot_z = 0.5 * (pts[0][1] + pts[0][2])
        pivot_x = 0.5 * (pts[0][0] + pts[1][0])
        def make_hinge(s):
            mv = [20.0, 0.0, 0.0, -30.0] if canard else [-22.0, -10.0 * s, 0.0, 0.0]
            return (
                np.array([s * pivot_x, y_base, pivot_z], dtype=np.float32),
                np.array([1.0, 0.0, 0.0], dtype=np.float32),
                mv,
            )
        self.add_airfoil_wing(stations, mirror=True, camber=0.0, hinge_info=make_hinge, chord_pts=5)

    def add_vertical_fins(self, root, tip, rudder_frac=0.31, mirror=True, movable=True):
        sides_list = (-1, 1) if mirror else (1,)
        for s in sides_list:
            x0, y0, le0, te0, ht0 = root
            x1, y1, le1, te1, ht1 = tip
            h0 = le0 + (1.0 - rudder_frac) * (te0 - le0)
            h1 = le1 + (1.0 - rudder_frac) * (te1 - le1)

            def build_vsurf(st_list, hinge_tuple):
                bm = bmesh.new()
                crease_layer = bm.edges.layers.float.new("crease_edge")
                chord_pts = 5
                ts = [0.5 * (1.0 - math.cos(math.pi * i / chord_pts)) for i in range(chord_pts + 1)]
                dx = s * (st_list[-1][0] - st_list[0][0])
                dy = st_list[-1][1] - st_list[0][1]
                span_len = math.hypot(dx, dy)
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
                self._finish_bmesh(bm, mat_id=SKIN, subdiv=0, sharp_deg=42.0, hinge=h_pt, axis=h_ax, moves=h_mv)

            build_vsurf(
                [(x0, y0, le0, h0, ht0), (x1, y1, le1, h1, ht1)],
                ((0, 0, 0), (0, 0, 0), (0, 0, 0, 0)),
            )
            if movable:
                p0 = np.array([s * x0, y0, h0], dtype=np.float32)
                p1 = np.array([s * x1, y1, h1], dtype=np.float32)
                brake = 22.0 * s if mirror else 0.0
                rud_hinge = (p0, p1 - p0, [0.0, 0.0, 24.0, brake])
            else:
                rud_hinge = ((0, 0, 0), (0, 0, 0), (0, 0, 0, 0))
            build_vsurf(
                [(x0, y0, h0, te0, ht0 * 0.55), (x1, y1, h1, te1, ht1 * 0.55)],
                rud_hinge,
            )

    def add_petal_nozzle(self, x, y_off, z_end, radius, petals=16, sawtooth=0.0):
        """Sculpted 3D convergent-divergent circular nozzle with turkey-feather petals & dark core."""
        bm = bmesh.new()
        rings = []
        specs = [
            (z_end - 1.40, radius + 0.16, 0.000, 0.0),
            (z_end - 0.90, radius + 0.12, 0.014, 0.0),
            (z_end - 0.34, radius + 0.05, 0.020, 0.0),
            (z_end,        radius * 0.95, 0.024, sawtooth),
        ]
        n_seg = petals * 2
        for z, r, flute, tooth in specs:
            ring = []
            for j in range(n_seg):
                a = j * (2.0 * math.pi / n_seg)
                dr = flute * (1.0 if j % 2 == 0 else -0.6)
                dz = tooth * (1.0 if j % 2 == 0 else -1.0)
                ring.append(bm.verts.new((x + (r + dr) * math.cos(a), y_off + (r + dr) * math.sin(a), z + dz)))
            rings.append(ring)
        for r0, r1 in zip(rings, rings[1:]):
            for j in range(n_seg):
                jn = (j + 1) % n_seg
                bm.faces.new((r0[j], r0[jn], r1[jn], r1[j]))
        cv0 = bm.verts.new(Vector((x, y_off, specs[0][0])))
        for j in range(n_seg):
            jn = (j + 1) % n_seg
            bm.faces.new((cv0, rings[0][jn], rings[0][j]))
        inner_ring = [
            bm.verts.new((
                x + radius * 0.85 * math.cos(j * 2.0 * math.pi / n_seg),
                y_off + radius * 0.85 * math.sin(j * 2.0 * math.pi / n_seg),
                z_end - 0.04,
            ))
            for j in range(n_seg)
        ]
        for j in range(n_seg):
            jn = (j + 1) % n_seg
            bm.faces.new((rings[-1][j], rings[-1][jn], inner_ring[jn], inner_ring[j]))
        self._finish_bmesh(bm, mat_id=METAL, subdiv=0, sharp_deg=38.0)

        self.add_loft(
            [
                (z_end - 0.35, y_off, radius * 0.86, radius * 0.86),
                (z_end - 0.02, y_off, radius * 0.86, radius * 0.86),
            ],
            x_offset=x, sides=24, mat_id=BLACK, subdiv=0, sharp_deg=45.0,
        )

    def add_round_nozzles(self, x_off, y_off, z_end, radius, z_intake, y_intake, w_intake, h_intake,
                          intake_shape=0.45, intake_rake=0.48, petals=14):
        for s in (-1, 1):
            x = x_off * s
            self.add_loft(
                [
                    (z_intake, y_intake, w_intake, h_intake),
                    (z_intake + 0.55, y_intake, w_intake * 1.06, h_intake * 1.04),
                    (z_intake * 0.15 + 0.8, y_off, radius + 0.30, radius + 0.25),
                    (z_end - 2.3, y_off, radius + 0.25, radius + 0.22),
                    (z_end - 1.35, y_off, radius + 0.14, radius + 0.13),
                ],
                x_offset=x, sides=16, shape_top=intake_shape, shape_bot=intake_shape,
                rake_front=intake_rake, mat_id=SKIN, subdiv=1, sharp_deg=34.0,
            )
            self.add_loft(
                [
                    (z_intake - 0.02, y_intake, w_intake * 0.88, h_intake * 0.84),
                    (z_intake + 0.45, y_intake, w_intake * 0.86, h_intake * 0.82),
                ],
                x_offset=x, sides=16, shape_top=intake_shape, shape_bot=intake_shape,
                rake_front=intake_rake * 1.08, mat_id=BLACK, subdiv=0, sharp_deg=35.0,
            )
            self.add_petal_nozzle(x, y_off, z_end, radius, petals=petals)

    def add_2d_stealth_nozzles(self, x_off, y_off, z_end, r_nom, z_intake, y_intake, w_intake, h_intake):
        for s in (-1, 1):
            x = x_off * s
            self.add_loft(
                [
                    (z_intake, y_intake, w_intake, h_intake),
                    (z_intake + 0.55, y_intake, w_intake + 0.08, h_intake + 0.04),
                    (0.5, y_off, 0.86, 0.62),
                    (z_end - 2.1, y_off, 0.84, 0.56),
                    (z_end - 1.05, y_off, 0.82, 0.50),
                ],
                x_offset=x, sides=16, shape_top=0.38, shape_bot=0.42,
                rake_front=0.52, mat_id=SKIN, subdiv=1, sharp_deg=34.0,
            )
            self.add_loft(
                [
                    (z_intake - 0.02, y_intake, w_intake * 0.89, h_intake * 0.85),
                    (z_intake + 0.42, y_intake, w_intake * 0.88, h_intake * 0.84),
                ],
                x_offset=x, sides=16, shape_top=0.38, shape_bot=0.42,
                rake_front=0.56, mat_id=BLACK, subdiv=0, sharp_deg=35.0,
            )
            self.add_loft(
                [
                    (z_end - 1.45, y_off, 0.84, 0.52),
                    (z_end - 0.72, y_off, 0.80, 0.48),
                    (z_end,        y_off, 0.76, r_nom),
                ],
                x_offset=x, sides=24, shape_top=0.22, shape_bot=0.22,
                mat_id=METAL, subdiv=0, sharp_deg=32.0,
            )
            for v_sign in (-1, 1):
                self.add_loft(
                    [
                        (z_end - 0.65, y_off + v_sign * (r_nom + 0.04), 0.70, 0.05),
                        (z_end + 0.04, y_off + v_sign * (r_nom * 0.90), 0.64, 0.03),
                    ],
                    x_offset=x, sides=12, shape_top=0.25, shape_bot=0.25,
                    mat_id=METAL, subdiv=0, sharp_deg=30.0,
                )
            self.add_loft(
                [
                    (z_end - 0.28, y_off, 0.67, r_nom * 0.82),
                    (z_end + 0.01, y_off, 0.67, r_nom * 0.82),
                ],
                x_offset=x, sides=24, shape_top=0.22, shape_bot=0.22,
                mat_id=BLACK, subdiv=0, sharp_deg=35.0,
            )

    def build(self):
        return merge_parts(self.submeshes)


# ---------------------------------------------------------------------------
# The 7 custom Blender-sculpted jets
# ---------------------------------------------------------------------------

def build_f16():
    """F-16C Fighting Falcon (Viper): sleek blended fuselage, ventral smiling chin intake,
    frameless teardrop bubble canopy, cropped-delta wings with tip rails, single tall fin."""
    b = BlenderJetBuilder("f16")
    # Sleek blended Viper fuselage with curved LERX shoulders
    b.add_loft(
        [
            (-7.50, -0.16, 0.02, 0.02, 0.02),
            (-6.50, -0.10, 0.30, 0.28, 0.26),
            (-5.20, -0.02, 0.56, 0.52, 0.44),
            (-3.80,  0.04, 0.76, 0.62, 0.48),
            (-2.10,  0.04, 1.18, 0.66, 0.52),
            ( 0.40,  0.02, 1.32, 0.66, 0.56),
            ( 3.20,  0.00, 1.14, 0.62, 0.56),
            ( 5.20, -0.08, 0.82, 0.58, 0.54),
            ( 6.00, -0.12, 0.72, 0.55, 0.53),
        ],
        sides=20, shape_top=0.92, shape_bot=0.86, chine=0.14, dorsal_ridge=0.04,
        mat_id=SKIN, subdiv=1, sharp_deg=38.0,
    )
    # Iconic frameless high-visibility Viper bubble canopy (rear bow only!) + sleek dorsal spine
    b.add_canopy(-5.15, 0.48, 3.05, 0.44, 0.84, frame_pos=(0.76,), spine_end=4.5)

    # Signature ventral smiling chin intake under cockpit
    b.add_loft(
        [
            (-3.25, -0.68, 0.62, 0.34, 0.38),
            (-2.60, -0.68, 0.68, 0.38, 0.42),
            ( 0.20, -0.48, 0.76, 0.48, 0.46),
            ( 3.50, -0.22, 0.74, 0.52, 0.50),
            ( 5.80, -0.14, 0.68, 0.54, 0.52),
        ],
        sides=16, shape_top=0.65, shape_bot=0.85, rake_front=0.45,
        mat_id=SKIN, subdiv=1, sharp_deg=36.0,
    )
    b.add_loft(
        [
            (-3.28, -0.68, 0.54, 0.27, 0.30),
            (-2.82, -0.68, 0.54, 0.27, 0.30),
        ],
        sides=16, shape_top=0.65, shape_bot=0.85, rake_front=0.50,
        mat_id=BLACK, subdiv=0, sharp_deg=35.0,
    )

    b.add_petal_nozzle(0.0, -0.14, 7.25, 0.56, petals=14)

    # Cropped-delta mid-wings with smooth LERX transition & flaperons
    b.add_wing_with_controls(
        [
            (0.58, -4.40, 3.60),
            (1.38, -1.65, 3.50),
            (3.30,  0.35, 3.32),
            (4.98,  1.88, 3.12),
        ],
        y_root=0.02, dihedral=0.0, thickness_ratio=0.042,
    )
    for s in (-1, 1):
        b.add_loft(
            [
                (1.10, 0.02, 0.02, 0.02),
                (1.45, 0.02, 0.08, 0.10),
                (3.35, 0.02, 0.07, 0.09),
                (3.60, 0.02, 0.02, 0.02),
            ],
            x_offset=4.96 * s, sides=10, mat_id=SKIN, subdiv=0, sharp_deg=42.0,
        )

    b.add_tailplanes([(0.82, 4.10, 6.70), (2.95, 5.75, 6.40)], y_base=-0.10, thickness=0.09)
    b.add_vertical_fins((0.0, 0.36, 1.95, 6.45, 0.14), (0.0, 3.55, 5.15, 6.72, 0.06), mirror=False)
    b.add_loft(
        [
            (2.20, 0.56, 0.16, 0.22),
            (6.60, 0.42, 0.13, 0.18),
            (7.05, 0.40, 0.04, 0.06),
        ],
        sides=12, mat_id=SKIN, subdiv=0, sharp_deg=38.0,
    )
    b.add_vertical_fins((0.46, -0.52, 3.55, 5.75, 0.06), (0.82, -1.24, 4.85, 5.85, 0.03), mirror=True, movable=False)
    return b.build()


def build_f35():
    """F-35A Lightning II: muscular stealth lifting fuselage with crisp continuous chines,
    twin DSI cheek intakes, diamond wings, twin canted stealth fins, serrated F135 nozzle."""
    b = BlenderJetBuilder("f35")
    b.add_loft(
        [
            (-7.85, -0.12, 0.02, 0.02, 0.02),
            (-6.80, -0.06, 0.40, 0.28, 0.22),
            (-5.50,  0.00, 0.78, 0.52, 0.38),
            (-4.00,  0.04, 1.12, 0.70, 0.52),
            (-2.60,  0.05, 1.60, 0.76, 0.58),
            ( 0.20,  0.04, 1.78, 0.80, 0.64),
            ( 3.00,  0.02, 1.66, 0.74, 0.60),
            ( 5.20, -0.02, 1.40, 0.58, 0.54),
            ( 6.20, -0.06, 0.88, 0.56, 0.52),
        ],
        sides=20, shape_top=1.12, shape_bot=0.62, chine=0.26, dorsal_ridge=0.07,
        mat_id=SKIN, subdiv=1, sharp_deg=35.0, crease_chine=True,
    )
    # Sleek forward-hinged single-piece stealth bubble canopy + muscular dorsal spine
    b.add_canopy(-5.70, 0.56, 3.30, 0.48, 0.78, frame_pos=(0.30,), spine_end=5.4)

    # Twin forward-swept DSI (Diverterless Supersonic Inlet) cheek intakes blended cleanly into shoulders
    for s in (-1, 1):
        b.add_loft(
            [
                (-3.35, -0.08, 0.44, 0.44),
                (-2.75, -0.06, 0.56, 0.48),
                ( 0.40, -0.02, 0.66, 0.52),
                ( 4.20, -0.04, 0.58, 0.48),
                ( 5.95, -0.06, 0.44, 0.42),
            ],
            x_offset=s * 1.02, sides=16, shape_top=0.35, shape_bot=0.45,
            rake_front=-0.42, mat_id=SKIN, subdiv=1, sharp_deg=34.0,
        )
        b.add_loft(
            [
                (-3.38, -0.08, 0.36, 0.37),
                (-2.95, -0.08, 0.36, 0.37),
            ],
            x_offset=s * 1.04, sides=14, shape_top=0.35, shape_bot=0.45,
            rake_front=-0.46, mat_id=BLACK, subdiv=0, sharp_deg=35.0,
        )

    # Massive single central Pratt & Whitney F135 stealth sawtooth circular nozzle
    b.add_petal_nozzle(0.0, -0.06, 7.45, 0.64, petals=15, sawtooth=0.10)

    b.add_wing_with_controls(
        [
            (0.85, -3.90, 4.10),
            (1.68, -2.00, 4.05),
            (3.75,  0.05, 3.65),
            (5.35,  1.65, 3.20),
        ],
        y_root=0.04, dihedral=-0.01, thickness_ratio=0.044,
    )
    b.add_tailplanes([(1.05, 4.30, 7.35), (3.45, 6.20, 7.05)], y_base=-0.06, thickness=0.10)
    b.add_vertical_fins((1.18, 0.16, 3.15, 6.75, 0.13), (2.25, 2.75, 5.75, 7.15, 0.06))
    return b.build()


def build_gripen():
    """JAS 39 Gripen: ultra-sleek compact Swedish delta-canard with close-coupled canards,
    lateral boxy intakes, clean delta wing with tip rails, tall slender single fin."""
    b = BlenderJetBuilder("gripen")
    b.add_loft(
        [
            (-7.05, -0.14, 0.02, 0.02, 0.02),
            (-6.00, -0.08, 0.30, 0.28, 0.26),
            (-4.70,  0.00, 0.54, 0.50, 0.44),
            (-3.20,  0.04, 0.66, 0.58, 0.50),
            (-1.20,  0.02, 0.86, 0.64, 0.54),
            ( 2.00,  0.00, 0.90, 0.62, 0.52),
            ( 4.60, -0.04, 0.78, 0.56, 0.50),
            ( 5.65, -0.08, 0.64, 0.52, 0.48),
        ],
        sides=20, shape_top=0.88, shape_bot=0.76, dorsal_ridge=0.05,
        mat_id=SKIN, subdiv=1, sharp_deg=36.0,
    )
    b.add_canopy(-4.70, 0.46, 2.75, 0.42, 0.76, frame_pos=(0.24, 0.76), spine_end=4.2)

    for s in (-1, 1):
        b.add_loft(
            [
                (-2.05, -0.12, 0.30, 0.38),
                (-1.55, -0.10, 0.36, 0.42),
                ( 1.20, -0.06, 0.38, 0.42),
                ( 4.80, -0.08, 0.30, 0.36),
            ],
            x_offset=s * 0.82, sides=16, shape_top=0.30, shape_bot=0.30,
            rake_front=0.35, mat_id=SKIN, subdiv=1, sharp_deg=34.0,
        )
        b.add_loft(
            [
                (-2.08, -0.12, 0.25, 0.32),
                (-1.72, -0.12, 0.25, 0.32),
            ],
            x_offset=s * 0.84, sides=14, shape_top=0.30, shape_bot=0.30,
            rake_front=0.38, mat_id=BLACK, subdiv=0, sharp_deg=35.0,
        )

    b.add_petal_nozzle(0.0, -0.08, 6.75, 0.50, petals=14)
    b.add_tailplanes([(0.68, -2.75, -0.85), (2.28, -1.15, -0.60)], y_base=0.18, thickness=0.075, canard=True)
    b.add_wing_with_controls(
        [
            (0.65, -1.35, 5.15),
            (1.25, -0.35, 5.05),
            (2.85,  1.80, 4.75),
            (4.20,  3.55, 4.45),
        ],
        y_root=-0.06, dihedral=-0.015, thickness_ratio=0.042, elevon=True,
    )
    for s in (-1, 1):
        b.add_loft(
            [
                (2.80, -0.10, 0.02, 0.02),
                (3.15, -0.10, 0.07, 0.09),
                (4.65, -0.10, 0.07, 0.09),
                (4.90, -0.10, 0.02, 0.02),
            ],
            x_offset=4.18 * s, sides=10, mat_id=SKIN, subdiv=0, sharp_deg=42.0,
        )
    b.add_vertical_fins((0.0, 0.34, 1.50, 6.15, 0.13), (0.0, 3.25, 4.95, 6.38, 0.06), mirror=False)
    return b.build()


def build_f22():
    b = BlenderJetBuilder("f22")
    b.add_loft(
        [
            (-9.45, -0.14, 0.02, 0.02, 0.02),
            (-8.50, -0.10, 0.34, 0.22, 0.17),
            (-7.30, -0.04, 0.66, 0.44, 0.32),
            (-5.80,  0.00, 0.94, 0.66, 0.46),
            (-4.20,  0.02, 1.24, 0.78, 0.56),
            (-3.20,  0.02, 1.94, 0.66, 0.54),
            (-0.50,  0.04, 2.28, 0.68, 0.54),
            ( 3.20,  0.02, 2.24, 0.64, 0.50),
            ( 5.60,  0.00, 2.02, 0.48, 0.38),
            ( 6.85, -0.02, 1.72, 0.24, 0.22),
        ],
        sides=20, shape_top=1.18, shape_bot=0.68, chine=0.22, dorsal_ridge=0.06,
        mat_id=SKIN, subdiv=1, sharp_deg=36.0, crease_chine=True,
    )
    b.add_canopy(-6.80, 0.48, 3.80, 0.52, 0.88, frame_pos=(0.24,), spine_end=4.2)
    b.add_2d_stealth_nozzles(0.94, -0.12, 7.72, 0.43, -3.72, -0.22, 0.82, 0.58)
    b.add_wing_with_controls(
        [(0.70, -6.70, 5.95), (2.05, -2.95, 6.08), (4.55, -0.25, 4.35), (6.78, 2.05, 2.98)],
        y_root=0.0, dihedral=-0.015, thickness_ratio=0.042,
    )
    b.add_tailplanes([(1.74, 4.36, 9.45), (4.35, 7.15, 7.92)], y_base=-0.14, thickness=0.10)
    b.add_vertical_fins((1.79, 0.04, 1.92, 6.97, 0.14), (3.22, 3.16, 5.63, 7.28, 0.07))
    return b.build()


def build_mig31():
    b = BlenderJetBuilder("mig31")
    b.add_loft(
        [
            (-11.35, -0.18, 0.02, 0.02, 0.02),
            (-10.10, -0.10, 0.36, 0.36, 0.36),
            ( -8.60,  0.00, 0.66, 0.66, 0.62),
            ( -7.20,  0.06, 0.82, 0.78, 0.72),
            ( -4.20,  0.08, 1.00, 0.94, 0.82),
            ( -2.40,  0.02, 1.38, 0.96, 0.86),
            (  1.20,  0.00, 1.94, 0.90, 0.84),
            (  6.80, -0.06, 2.00, 0.88, 0.82),
            (  8.95, -0.12, 1.72, 0.64, 0.62),
        ],
        sides=20, shape_top=0.64, shape_bot=0.58, dorsal_ridge=0.05,
        mat_id=SKIN, subdiv=1, sharp_deg=35.0,
    )
    b.add_canopy(-7.86, 0.70, 4.30, 0.50, 0.80, frame_pos=(0.20, 0.54, 0.84), spine_end=7.5)
    b.add_round_nozzles(1.05, -0.24, 10.10, 0.73, -3.30, -0.22, 0.98, 1.00,
                        intake_shape=0.28, intake_rake=0.55, petals=14)
    for s in (-1, 1):
        b.add_loft(
            [(-3.65, -0.18, 0.05, 0.92), (-2.85, -0.18, 0.05, 0.96)],
            x_offset=s * 1.12, sides=8, shape_top=0.25, mat_id=SKIN, subdiv=0, sharp_deg=30.0,
        )
    b.add_wing_with_controls(
        [(0.95, -2.42, 4.70), (2.05, -1.60, 4.68), (4.60, 1.37, 4.65), (6.73, 3.27, 4.62)],
        y_root=0.14, dihedral=-0.035, thickness_ratio=0.044,
    )
    for s in (-1, 1):
        b.add_loft(
            [(0.1, 0.22, 0.03, 0.16), (4.1, 0.12, 0.025, 0.12)],
            x_offset=s * 3.85, sides=8, mat_id=SKIN, subdiv=0, sharp_deg=30.0,
        )
    b.add_tailplanes([(1.78, 5.80, 10.51), (4.42, 9.03, 9.80)], y_base=-0.16, thickness=0.11)
    b.add_vertical_fins((1.78, 0.12, 3.16, 9.01, 0.14), (2.12, 4.27, 7.64, 9.53, 0.07))
    b.add_vertical_fins((1.72, -0.68, 5.00, 8.55, 0.08), (1.92, -1.78, 7.50, 8.60, 0.04), movable=False)
    return b.build()


def build_su35():
    b = BlenderJetBuilder("su35")
    b.add_loft(
        [
            (-10.95, -0.36, 0.02, 0.02, 0.02),
            ( -9.60, -0.18, 0.36, 0.35, 0.35),
            ( -8.10, -0.02, 0.62, 0.62, 0.58),
            ( -6.50,  0.08, 0.78, 0.75, 0.68),
            ( -4.60,  0.12, 0.88, 0.78, 0.68),
            ( -2.40,  0.12, 1.16, 0.72, 0.58),
            (  0.40,  0.04, 1.68, 0.64, 0.44),
            (  3.80,  0.02, 1.76, 0.52, 0.34),
            (  5.90,  0.06, 0.82, 0.42, 0.32),
            (  7.60,  0.10, 0.46, 0.35, 0.28),
            ( 10.40,  0.06, 0.26, 0.22, 0.18),
            ( 10.95,  0.06, 0.05, 0.06, 0.05),
        ],
        sides=20, shape_top=0.96, shape_bot=0.88, dorsal_ridge=0.06,
        mat_id=SKIN, subdiv=1, sharp_deg=38.0,
    )
    b.add_loft(
        [(-7.88, 0.64, 0.03, 0.03), (-7.74, 0.70, 0.11, 0.11), (-7.56, 0.66, 0.08, 0.08)],
        x_offset=0.14, sides=12, mat_id=GLASS, subdiv=0, sharp_deg=60.0,
    )
    b.add_canopy(-7.52, 0.64, 3.92, 0.50, 0.90, frame_pos=(0.24, 0.78), spine_end=5.4)
    b.add_round_nozzles(1.48, -0.37, 8.82, 0.59, -2.02, -0.50, 0.78, 0.68,
                        intake_shape=0.34, intake_rake=0.52, petals=14)
    b.add_wing_with_controls(
        [(0.60, -7.45, 6.60), (1.78, -4.13, 5.67), (2.48, -1.87, 5.23), (4.80, 0.63, 4.93), (7.35, 3.48, 4.65)],
        y_root=0.02, dihedral=-0.015, thickness_ratio=0.044,
    )
    for s in (-1, 1):
        b.add_loft(
            [(2.50, -0.08, 0.02, 0.02), (2.95, -0.08, 0.11, 0.13), (5.25, -0.08, 0.10, 0.12), (5.55, -0.08, 0.03, 0.03)],
            x_offset=7.30 * s, sides=12, mat_id=SKIN, subdiv=0, sharp_deg=42.0,
        )
    b.add_tailplanes([(1.78, 4.68, 9.46), (4.91, 8.10, 8.71)], y_base=-0.16, thickness=0.10)
    b.add_vertical_fins((1.86, -0.05, 2.38, 7.80, 0.13), (2.01, 3.72, 6.21, 8.00, 0.07))
    b.add_vertical_fins((1.95, -0.45, 4.00, 7.10, 0.08), (2.20, -1.65, 6.65, 7.47, 0.04), movable=False)
    return b.build()


def build_su57():
    b = BlenderJetBuilder("su57")
    b.add_loft(
        [
            (-10.05, -0.20, 0.02, 0.02, 0.02),
            ( -8.80, -0.10, 0.42, 0.28, 0.22),
            ( -7.20, -0.02, 0.76, 0.50, 0.36),
            ( -5.40,  0.02, 1.02, 0.68, 0.46),
            ( -4.20,  0.04, 1.48, 0.74, 0.48),
            ( -2.05,  0.05, 2.54, 0.64, 0.44),
            (  2.30,  0.02, 2.75, 0.60, 0.42),
            (  5.25,  0.00, 2.36, 0.44, 0.34),
            (  6.35,  0.02, 1.38, 0.32, 0.26),
            (  7.80,  0.05, 0.56, 0.28, 0.22),
            ( 10.05,  0.06, 0.16, 0.14, 0.12),
        ],
        sides=20, shape_top=1.15, shape_bot=0.72, chine=0.25, dorsal_ridge=0.05,
        mat_id=SKIN, subdiv=1, sharp_deg=36.0, crease_chine=True,
    )
    b.add_canopy(-6.96, 0.52, 3.72, 0.50, 0.84, frame_pos=(0.24, 0.76), spine_end=5.0)
    b.add_round_nozzles(1.63, -0.28, 8.46, 0.56, -2.86, -0.40, 0.78, 0.64,
                        intake_shape=0.35, intake_rake=0.56, petals=14)
    b.add_wing_with_controls(
        [(0.75, -7.30, 6.10), (2.75, -2.43, 5.62), (5.20, 0.30, 4.62), (7.05, 2.36, 3.75)],
        y_root=0.02, dihedral=-0.01, thickness_ratio=0.042,
    )
    b.add_tailplanes([(2.04, 4.10, 9.24), (5.04, 7.46, 8.03)], y_base=-0.12, thickness=0.10)
    b.add_vertical_fins((2.12, 0.00, 3.55, 7.52, 0.12), (3.39, 2.38, 6.25, 7.75, 0.06))
    return b.build()


PROCEDURAL_BUILDERS = {
    "f16": build_f16,
    "f35": build_f35,
    "gripen": build_gripen,
    "f22": build_f22,
    "mig31": build_mig31,
    "su35": build_su35,
    "su57": build_su57,
}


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
    out_ax = [axis[keep_idx]]
    out_mv = [moves[keep_idx]]

    cut_segments = []
    for i in np.flatnonzero(straddle):
        poly = np.concatenate([v[i], n[i]], axis=1)
        lo, hi, crosses = clip_poly_plane(poly, axis_idx, plane_val)
        if len(crosses) == 2:
            cut_segments.append((crosses[0], crosses[1], hinge[i], axis[i], moves[i]))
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
                out_ax.append(axis[i:i + 1])
                out_mv.append(moves[i:i + 1])

    if add_caps and len(cut_segments) >= 3:
        pts = np.array([s[0] for s in cut_segments] + [s[1] for s in cut_segments], dtype=np.float32)
        center = pts.mean(axis=0)
        ref_h, ref_ax, ref_mv = cut_segments[0][2], cut_segments[0][3], cut_segments[0][4]
        moving_segs = [s for s in cut_segments if np.any(s[4] != 0)]
        if len(moving_segs) > len(cut_segments) // 2:
            ref_h, ref_ax, ref_mv = moving_segs[0][2], moving_segs[0][3], moving_segs[0][4]

        normal_vec = np.zeros(3, dtype=np.float32)
        normal_vec[axis_idx] = 1.0
        inset = 0.018
        shrink = 0.90

        cap_v, cap_n = [], []
        for p0, p1, _, _, _ in cut_segments:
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
            out_ax.append(np.tile(ref_ax, (k, 1)))
            out_mv.append(np.tile(ref_mv, (k, 1)))

    return {
        "v": np.concatenate(out_v, axis=0),
        "n": np.concatenate(out_n, axis=0),
        "m": np.concatenate(out_m, axis=0),
        "hinge": np.concatenate(out_h, axis=0),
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


def main():
    argv = sys.argv[sys.argv.index("--") + 1:]
    src_bin = Path(argv[0])
    out_bin = Path(argv[1])

    parsed, raw_records = read_models_bin(src_bin)
    assert len(parsed) == 13, f"Expected 13 models (12 planes + carrier), got {len(parsed)}"

    out_records = []
    for idx, name in enumerate(PLANES):
        if name in PROCEDURAL_BUILDERS:
            model = PROCEDURAL_BUILDERS[name]()
        else:
            model = upgrade_imported_jet(name, parsed[ORIG_INDEX[name]])
        model = apply_structural_cuts(idx, model)

        v = model["v"]
        lo, hi = v.reshape(-1, 3).min(0), v.reshape(-1, 3).max(0)
        moved = int(np.any(model["moves"] != 0, axis=1).sum())
        print(
            f"[{idx:2d}] {name:8s}: {len(v):5d} tris, size={np.round(hi - lo, 2)}, "
            f"z=[{lo[2]:6.2f}, {hi[2]:5.2f}], moving_tris={moved}"
        )
        out_records.append(pack_model(model))

    out_records.append(raw_records[12])
    out_bin.write_bytes(struct.pack("<I", len(out_records)) + b"".join(out_records))
    print(f"Wrote {out_bin} ({out_bin.stat().st_size:,} bytes)")


if __name__ == "__main__":
    main()
