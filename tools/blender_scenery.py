"""High-detail Blender 5.3 map & scenery asset builder for Mumina Dogfight.

Run with:
    blender --background --python tools/blender_scenery.py -- assets/models.bin assets/scenery.bin

1. Replaces index 12 (CARRIER) inside assets/models.bin with a sculpted modern Nimitz/Ford-class
   nuclear supercarrier matching exact catapult, parked-jet, and masthead-beacon coordinates.
2. Generates assets/scenery.bin containing Blender-crafted map & prop models with smooth/weighted
   normals and crisp architectural bevels:
     0: MISSILE      (AIM-9X / AMRAAM sleek 16-sided body, glass seeker dome, beveled fins)
     1: SHARD        (jagged bent metal wreckage panel)
     2: BOX          (architectural building block with recessed rooftop parapet & HVAC)
     3: HOUSE        (sculpted Nordic/European house with overhanging eaves, ridge cap, chimney)
     4: MAST         (16-sided tapered wind-turbine tower with base flange, door & yaw collar)
     5: ROTOR        (aerodynamic nose spinner + 3 twisted airfoil blades with red aviation tips)
     6: HANGAR       (reinforced military HAS arch with blast ribs, side buttresses & blast doors)
     7: RADAR_PANEL  (early-warning phased-array radar panel with structural truss & hazard bar)
     8–13: house variants, farm, industrial and retail architecture
    14–15: bridge deck and pier
    16–20: control tower, tanker, container, church and lookout
    21–22: street tree and hedge
"""
import math
import struct
import sys
from pathlib import Path

import bpy
import bmesh
import numpy as np
from mathutils import Vector

# Material IDs matching client/src/gfx/wgsl/model.wgsl
BLACK = 2
GLASS = 3
HULL_GRAY = 5
DECK = 6
WHITE = 7
DARK_GRAY = 8
DARK_RED = 9
YELLOW = 10
WALL = 11
TRIM = 12
ROOF = 13
TURBINE = 14
CORRUGATED = 21
DOOR = 22

DTYPE = np.dtype([
    ("p", "<i2", 3), ("m", "<i2"), ("n", "i1", 4),
    ("hinge", "<i2", 4), ("axis", "i1", 4), ("moves", "i1", 4),
])


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def extract_part(bm, mat_id, subdiv=0, sharp_deg=36.0, bevel_width=0.0):
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)

    sharp_rad = math.radians(sharp_deg)
    crease_layer = bm.edges.layers.float.verify()
    for e in bm.edges:
        if len(e.link_faces) < 2:
            e[crease_layer] = 1.0
            e.smooth = False
        else:
            ang = e.calc_face_angle(0.0)
            if ang >= sharp_rad:
                e[crease_layer] = 1.0
                e.smooth = False
            else:
                e.smooth = True
    for f in bm.faces:
        f.smooth = True

    me = bpy.data.meshes.new("m")
    bm.to_mesh(me)
    bm.free()

    obj = bpy.data.objects.new("o", me)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj

    obj["material_id"] = mat_id
    if bevel_width > 0.0:
        bev = obj.modifiers.new("Bevel", "BEVEL")
        bev.width = bevel_width
        bev.segments = 1
        bev.limit_method = "ANGLE"
        bev.angle_limit = math.radians(32.0)

    if subdiv > 0:
        sub = obj.modifiers.new("Subsurf", "SUBSURF")
        sub.subdivision_type = "CATMULL_CLARK"
        sub.levels = subdiv
        sub.render_levels = subdiv
        sub.use_creases = True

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

    me2 = bpy.data.meshes.new("m2")
    bm2.to_mesh(me2)
    bm2.free()
    obj2 = bpy.data.objects.new("o2", me2)
    bpy.context.scene.collection.objects.link(obj2)

    wn = obj2.modifiers.new("WN", "WEIGHTED_NORMAL")
    wn.mode = "FACE_AREA"
    wn.weight = 65
    wn.keep_sharp = True

    dg = bpy.context.evaluated_depsgraph_get()
    ev = obj2.evaluated_get(dg)
    fme = ev.to_mesh()
    fme.calc_loop_triangles()

    verts = np.empty(len(fme.vertices) * 3, dtype=np.float32)
    fme.vertices.foreach_get("co", verts)
    verts = verts.reshape(-1, 3)
    ntris = len(fme.loop_triangles)
    if ntris == 0:
        ev.to_mesh_clear()
        return None

    tri_loops = np.empty(ntris * 3, dtype=np.int32)
    fme.loop_triangles.foreach_get("loops", tri_loops)
    loop_verts = np.empty(len(fme.loops), dtype=np.int32)
    fme.loops.foreach_get("vertex_index", loop_verts)
    cn = np.empty(len(fme.loops) * 3, dtype=np.float32)
    fme.corner_normals.foreach_get("vector", cn)
    cn = cn.reshape(-1, 3)

    v = verts[loop_verts[tri_loops]].reshape(ntris, 3, 3)
    n = cn[tri_loops].reshape(ntris, 3, 3)
    area = np.linalg.norm(np.cross(v[:, 1] - v[:, 0], v[:, 2] - v[:, 0]), axis=1)
    keep = area > 1e-8
    v, n = v[keep], n[keep]
    ev.to_mesh_clear()
    if len(v) == 0:
        return None
    return {"v": v.astype(np.float32), "n": n.astype(np.float32), "m": np.full(len(v), mat_id, dtype=np.int16)}


class PropBuilder:
    def __init__(self):
        self.parts = []

    def add_box(self, cx, cy, cz, sx, sy, sz, mat_id, bevel=0.0, rot_y=0.0, rot_x=0.0, rot_z=0.0):
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1.0)
        ca, sa = math.cos(rot_y), math.sin(rot_y)
        cxr, sxr = math.cos(rot_x), math.sin(rot_x)
        czr, szr = math.cos(rot_z), math.sin(rot_z)
        for v in bm.verts:
            x, y, z = v.co.x * sx, v.co.y * sy, v.co.z * sz
            if rot_z != 0.0:
                x, y = x * czr - y * szr, x * szr + y * czr
            if rot_x != 0.0:
                y, z = y * cxr - z * sxr, y * sxr + z * cxr
            if rot_y != 0.0:
                x, z = x * ca + z * sa, -x * sa + z * ca
            v.co = Vector((x + cx, y + cy, z + cz))
        part = extract_part(bm, mat_id, bevel_width=bevel)
        if part:
            self.parts.append(part)

    def add_cylinder(self, cx, y0, y1, cz, r0, r1, sides, mat_id, sharp_deg=42.0):
        bm = bmesh.new()
        bot, top = [], []
        for i in range(sides):
            a = i * 2.0 * math.pi / sides
            bot.append(bm.verts.new((cx + math.cos(a) * r0, y0, cz + math.sin(a) * r0)))
            top.append(bm.verts.new((cx + math.cos(a) * r1, y1, cz + math.sin(a) * r1)))
        for i in range(sides):
            j = (i + 1) % sides
            bm.faces.new((bot[i], top[i], top[j], bot[j]))
        cb = bm.verts.new((cx, y0, cz))
        ct = bm.verts.new((cx, y1, cz))
        for i in range(sides):
            j = (i + 1) % sides
            bm.faces.new((cb, bot[j], bot[i]))
            bm.faces.new((ct, top[i], top[j]))
        part = extract_part(bm, mat_id, sharp_deg=sharp_deg)
        if part:
            self.parts.append(part)

    def add_sphere(self, cx, cy, cz, rx, ry, rz, mat_id, segs=14, rings=8):
        bm = bmesh.new()
        bmesh.ops.create_uvsphere(bm, u_segments=segs, v_segments=rings, radius=1.0)
        for v in bm.verts:
            v.co = Vector((v.co.x * rx + cx, v.co.y * ry + cy, v.co.z * rz + cz))
        part = extract_part(bm, mat_id, sharp_deg=70.0)
        if part:
            self.parts.append(part)

    def add_extruded_poly_y(self, outline_xz, y0, y1, mat_id, bevel=0.0):
        """Extrude a 2D polygon in XZ vertically from y0 to y1."""
        bm = bmesh.new()
        bot = [bm.verts.new((x, y0, z)) for x, z in outline_xz]
        top = [bm.verts.new((x, y1, z)) for x, z in outline_xz]
        n = len(outline_xz)
        for i in range(n):
            j = (i + 1) % n
            bm.faces.new((bot[i], top[i], top[j], bot[j]))
        bm.faces.new(list(reversed(bot)))
        bm.faces.new(top)
        part = extract_part(bm, mat_id, bevel_width=bevel)
        if part:
            self.parts.append(part)

    def add_loft_z(self, rings_spec, sides, mat_id, sharp_deg=42.0):
        """Loft circular/elliptical rings along Z: list of (z, y, rx, ry)."""
        bm = bmesh.new()
        rings = []
        for z, yc, rx, ry in rings_spec:
            ring = []
            for i in range(sides):
                a = i * 2.0 * math.pi / sides
                ring.append(bm.verts.new((math.cos(a) * rx, yc + math.sin(a) * ry, z)))
            rings.append(ring)
        for r0, r1 in zip(rings, rings[1:]):
            for i in range(sides):
                j = (i + 1) % sides
                bm.faces.new((r0[i], r0[j], r1[j], r1[i]))
        c0 = bm.verts.new((0.0, rings_spec[0][1], rings_spec[0][0]))
        c1 = bm.verts.new((0.0, rings_spec[-1][1], rings_spec[-1][0]))
        for i in range(sides):
            j = (i + 1) % sides
            bm.faces.new((c0, rings[0][j], rings[0][i]))
            bm.faces.new((c1, rings[-1][i], rings[-1][j]))
        part = extract_part(bm, mat_id, sharp_deg=sharp_deg)
        if part:
            self.parts.append(part)

    def build(self):
        return {
            k: np.concatenate([p[k] for p in self.parts], axis=0)
            for k in ("v", "n", "m")
        }


def pack_static(d, scale_override=None):
    v = d["v"].reshape(-1, 3)
    n = d["n"].reshape(-1, 3)
    n_len = np.linalg.norm(n, axis=1, keepdims=True)
    n = np.where(n_len > 1e-6, n / np.maximum(n_len, 1e-6), np.array([0.0, 1.0, 0.0]))
    scale = float(scale_override) if scale_override is not None else float(np.abs(v).max())
    corners = len(v)
    rec = np.zeros(corners, dtype=DTYPE)
    rec["p"] = np.clip(np.round(v / scale * 32767.0), -32767, 32767).astype(np.int16)
    rec["m"] = np.repeat(d["m"], 3).astype(np.int16)
    rec["n"][:, :3] = np.clip(np.round(n * 127.0), -127, 127).astype(np.int8)
    return struct.pack("<fI", scale, corners) + rec.tobytes()


# ---------------------------------------------------------------------------
# 1. MODERN NUCLEAR SUPERCARRIER (Nimitz / Ford-class inspired!)
# Exact invariants:
# - Carrier placed at `base - Vec3::Y * 5.5`
# - Flight deck top at model y = 16.90 (world y = 11.40) -> parked jets & catapults sit flush!
# - Highest mast tip at model (15.2, 43.5, -27.2) -> world (15.2, 38.0, -27.2) matches MAST beacon!
# - Catapult tracks: (-7,-14)->(-4,-73) and (8,-14)->(5,-73)
# ---------------------------------------------------------------------------

def build_carrier():
    b = PropBuilder()

    # Flared modern warship hull: 4 vertical stations from keel (y=0) to hangar deck (y=15.6)
    # Station profile: (z, half_width_keel, half_width_waterline, half_width_hangar)
    hull_stations = [
        (-86.5,  0.4,  1.2,  8.8),   # Sharp raked bow flaring into wide flat-top bow
        (-74.0,  4.2,  7.2, 12.2),
        (-56.0,  8.6, 11.2, 13.4),
        (-30.0, 10.6, 12.6, 13.8),
        ( 10.0, 10.8, 12.8, 13.8),
        ( 54.0, 10.0, 12.2, 13.5),
        ( 78.0,  7.6, 10.4, 13.0),
        ( 91.5,  4.8,  8.2, 12.4),   # Broad modern transom stern
    ]

    # Build lower red anti-fouling hull (y=0..4.8) and upper navy grey armored hull (y=4.8..15.7)
    def build_hull_band(y_lo, y_hi, w_lo_idx, w_hi_idx, mat_id):
        bm = bmesh.new()
        rings = []
        for st in hull_stations:
            z = st[0]
            wl, wh = st[w_lo_idx], st[w_hi_idx]
            rings.append([
                bm.verts.new((-wl, y_lo, z)),
                bm.verts.new(( wl, y_lo, z)),
                bm.verts.new(( wh, y_hi, z)),
                bm.verts.new((-wh, y_hi, z)),
            ])
        for r0, r1 in zip(rings, rings[1:]):
            # Bottom, starboard, top, port
            bm.faces.new((r0[0], r0[1], r1[1], r1[0]))
            bm.faces.new((r0[1], r0[2], r1[2], r1[1]))
            bm.faces.new((r0[2], r0[3], r1[3], r1[2]))
            bm.faces.new((r0[3], r0[0], r1[0], r1[3]))
        # Bow & stern caps
        bm.faces.new((rings[0][0], rings[0][3], rings[0][2], rings[0][1]))
        bm.faces.new((rings[-1][0], rings[-1][1], rings[-1][2], rings[-1][3]))
        part = extract_part(bm, mat_id, sharp_deg=35.0)
        if part:
            b.parts.append(part)

    build_hull_band(0.0, 5.2, 1, 2, DARK_RED)
    build_hull_band(5.2, 15.8, 2, 3, HULL_GRAY)

    # Hangar bay openings along hull sides (dark recessed shadow rectangles)
    for side in (-1.0, 1.0):
        for z_bay in (-18.0, 26.0, 56.0):
            b.add_box(side * 13.7, 11.2, z_bay, 0.5, 4.4, 13.0, BLACK)

    # Main modern angled-style flight deck slab (y = 15.7 .. 16.90, flush at y=16.90!)
    # Wide flat bow covering both catapults + port angled-deck overhang + starboard island sponson
    deck_outline = [
        (-10.5, -86.5),
        ( 10.5, -86.5),
        ( 14.2, -62.0),
        ( 18.8, -36.0),  # Starboard island sponson
        ( 18.8,  -6.0),
        ( 15.5,  14.0),
        ( 15.2,  68.0),
        ( 13.4,  92.0),  # Stern
        (-13.4,  92.0),
        (-17.8,  66.0),  # Port angled-deck overhang
        (-19.2,  16.0),
        (-16.5, -30.0),
        (-13.2, -62.0),
    ]
    # Structural dark steel deck skirt / gallery deck beneath flight deck
    b.add_extruded_poly_y(deck_outline, 15.4, 16.72, DARK_GRAY)
    # Non-skid asphalt/steel flight deck surface right at y = 16.90
    b.add_extruded_poly_y(deck_outline, 16.72, 16.90, DECK)

    # Deck markings (thin flush slabs at y = 16.90..16.94 — under catapult test tolerance!)
    # Bow centerline & angled landing runway stripes (white)
    b.add_box(0.5, 16.92, -44.0, 0.45, 0.04, 72.0, WHITE)
    # Angled landing area centerline & side boundary lines (tilted ~8 deg port)
    b.add_box(-4.2, 16.92, 34.0, 0.55, 0.04, 102.0, WHITE, rot_y=math.radians(7.0))
    b.add_box(-11.8, 16.92, 34.0, 0.35, 0.04, 96.0, WHITE, rot_y=math.radians(7.0))
    b.add_box(3.4, 16.92, 34.0, 0.35, 0.04, 96.0, WHITE, rot_y=math.radians(7.0))
    # Yellow foul lines & bow safety markings
    b.add_box(11.4, 16.92, 24.0, 0.35, 0.04, 118.0, YELLOW)
    b.add_box(-13.5, 16.92, -42.0, 0.30, 0.04, 48.0, YELLOW, rot_y=math.radians(-6.0))
    b.add_box(0.0, 16.92, -84.5, 19.0, 0.04, 0.55, YELLOW)
    b.add_box(0.0, 16.92, 90.2, 25.0, 0.04, 0.55, YELLOW)

    # 2 Bow Catapult Tracks (matching CATAPULTS in vapour.rs!) + Jet Blast Deflectors (JBDs)
    for x0, x1 in [(-7.0, -4.0), (8.0, 5.0)]:
        xm = 0.5 * (x0 + x1)
        angle = math.atan2(x1 - x0, -59.0)
        b.add_box(xm, 16.92, -43.5, 0.55, 0.05, 60.0, DARK_GRAY, rot_y=angle)
        # Raised angled Jet Blast Deflector behind each catapult
        b.add_box(x0 + 0.2, 17.5, -10.5, 5.2, 1.4, 2.2, DARK_GRAY, rot_x=math.radians(-32.0))

    # 4 Arresting gear cables across stern landing zone
    for z_wire in (46.0, 54.0, 62.0, 70.0):
        b.add_box(-2.5, 16.93, z_wire, 16.0, 0.06, 0.16, BLACK)

    # 2 Side Deck Aircraft Elevators (outboard platforms with yellow safety border)
    for sx, ez in [(16.8, -50.0), (16.2, 34.0), (-16.8, 48.0)]:
        b.add_box(sx, 16.2, ez, 4.8, 1.35, 15.0, DARK_GRAY)
        b.add_box(sx, 16.91, ez, 4.4, 0.04, 14.4, YELLOW)
        b.add_box(sx, 16.92, ez, 3.8, 0.04, 13.6, DECK)

    # Defensive CIWS / Sea Sparrow sponsons along hull edges
    for sx, sz in [(-14.0, -68.0), (14.2, -68.0), (-15.0, 82.0), (14.6, 82.0)]:
        b.add_box(sx, 14.5, sz, 3.6, 2.4, 4.4, HULL_GRAY, bevel=0.15)
        b.add_cylinder(sx, 15.7, 17.6, sz, 0.65, 0.55, 10, WHITE)

    # Modern Stepped Starboard Island Superstructure (x=12.6..18.2, z=-34..-10)
    # Main lower island hull
    b.add_box(15.2, 21.8, -22.5, 5.4, 9.8, 22.0, HULL_GRAY, bevel=0.25)
    # Upper stepped bridge & Pri-Fly flight control deck
    b.add_box(15.0, 28.4, -24.0, 4.6, 4.2, 14.5, HULL_GRAY, bevel=0.20)
    # Phased-array SPY-6 octagonal radar panels mounted on island faces
    b.add_box(12.42, 24.5, -24.0, 0.25, 3.2, 3.2, WHITE)
    b.add_box(15.0, 24.5, -33.6, 3.0, 3.0, 0.25, WHITE)
    b.add_box(15.0, 24.5, -11.4, 3.0, 3.0, 0.25, WHITE)
    # Aft exhaust uptake / superstructure tower
    b.add_box(15.4, 29.8, -15.5, 3.8, 6.2, 6.8, HULL_GRAY, bevel=0.2)
    b.add_box(15.4, 33.1, -15.5, 3.2, 0.6, 5.8, BLACK)

    # White SATCOM spherical radomes on island roof
    b.add_sphere(14.8, 31.8, -19.5, 1.25, 1.25, 1.25, WHITE)
    b.add_sphere(15.2, 31.4, -30.0, 0.95, 0.95, 0.95, WHITE)

    # Primary tall radar mast — peaks at EXACTLY (15.2, 43.5, -27.2) so world top = (15.2, 38.0, -27.2) == MAST!
    b.add_cylinder(15.2, 30.2, 43.5, -27.2, 0.85, 0.22, 12, HULL_GRAY)
    # Crossbars & rotating air-search radar bars on the mast
    b.add_box(15.2, 38.2, -27.2, 6.8, 0.35, 0.45, DARK_GRAY)
    b.add_box(15.2, 41.2, -27.2, 4.6, 0.85, 0.35, WHITE)
    b.add_box(15.2, 35.0, -27.2, 5.4, 0.35, 0.35, DARK_GRAY)
    # Secondary aft electronic warfare mast
    b.add_cylinder(15.4, 33.0, 39.2, -15.5, 0.42, 0.14, 10, DARK_GRAY)
    b.add_box(15.4, 37.2, -15.5, 3.4, 0.55, 0.35, WHITE)

    # Overhanging bridge decks, glazing and mullions visible from the approach.
    for y, z, length, width in [(25.15,-29,9.6,6.12),(29.28,-24.42,14.6,5.9)]:
        b.add_box(15.15,y,z,width,1.19,length,GLASS,bevel=.23)
        for dy in (-.68,.68):
            b.add_box(15.15,y+dy,z,width+.57,.22,length+.6,HULL_GRAY,bevel=.09)
        for side in (-1,1):
            for dz in np.linspace(-length/2+.24,length/2-.24,round(length/1.6)):
                b.add_box(15.15+side*width*.5,y,z+dz,.14,1.26,.135,HULL_GRAY)
            for dx in (-1.68,0,1.68):
                b.add_box(15.15+dx,y,z+side*length*.5,.135,1.26,.16,HULL_GRAY)
    # Lattice braces, paired antenna whips and a railed observation platform.
    b.add_box(15.2,34.35,-27.2,4.35,.24,3.8,HULL_GRAY)
    for side in (-1,1):
        b.add_box(15.2+side*1.04,32.43,-27.2,.26,4.41,.33,HULL_GRAY,rot_z=side*.37)
        b.add_box(15.2+side*1.39,36.64,-27.2,.16,4.15,.22,DARK_GRAY,rot_z=-side*.85)
        b.add_box(15.2+side*2.08,35.22,-27.2,.11,.11,3.73,WHITE)
        for dz in (-1.8,0,1.8):
            b.add_box(15.2+side*2.08,34.82,-27.2+dz,.10,.9,.10,WHITE)
        b.add_cylinder(15.2+side*3.22,38.2,40.5,-27.2,.088,.037,6,HULL_GRAY)
        for z in (-31,-21,-14):
            b.add_cylinder(15.2+side*1.65,26.5,34.4,z,.096,.037,6,DARK_GRAY)
        # Recessed boat galleries, boat cradles and sponson braces.
        for z in (-18,26,56):
            x = side*13.96
            for y in (8.95,13.43):
                b.add_box(x,y,z,1.66,.35,13.7,HULL_GRAY)
            for dz in (-6.5,-2.16,2.16,6.5):
                b.add_box(x,11.2,z+dz,1.24,4.55,.29,HULL_GRAY)
            for dz in (-4.2,0,4.2):
                b.add_box(x+side*.36,9.67,z+dz,1.09,1.11,3.5,WHITE,bevel=.39)
        for z in (-55,-48,-41,-31,-24,-17,-10,-3,4,11,18,25,32,39,46,53,60,67):
            edge = np.interp(z, *zip(*sorted((z0,abs(x0)) for x0,z0 in deck_outline if x0*side>0)))
            b.add_box(side*edge,15.92,z,.82,.59,6.88,HULL_GRAY)
            b.add_box(side*edge,16.33,z,.56,.27,.68,YELLOW)
            if edge > 14.5:
                b.add_box(side*(edge+12.6)/2,13.73,z,.48,math.hypot(edge-12.6,4),.45,
                          HULL_GRAY,rot_z=-side*math.atan2(edge-12.6,4))

    # Landing threshold, touchdown bars and bow chevrons, below the arrestor cables.
    for side in (-1,1):
        for z in (5,13,21,29,37,77,81):
            x = -4.2 + (z-34)*math.tan(math.radians(7)) + side*5.96
            b.add_box(x,16.925,z,2.16,.038,.52,WHITE,rot_y=math.radians(7))
        for i in range(5):
            b.add_box(.5+side*1.49,16.925,-72+i*3,3.16,.039,.41,WHITE,rot_y=-side*.51)
        for i in range(6):
            b.add_box(side*(1.55+i*1.7),16.925,87,.76,.038,3.8,WHITE)
        for z in (-66,-61,-56,-51,-46,-41,-36,-31,-26,-21):
            x = .5 + side*(6 + (z+43.5)*3/59)
            b.add_box(x+side*.63,16.925,z,.28,.036,2.43,YELLOW,rot_y=side*.051)

    return b.build()


# ---------------------------------------------------------------------------
# 2. SCENERY & PROP MODELS (assets/scenery.bin)
# ---------------------------------------------------------------------------

def build_missile():
    """Sleek 16-sided AIM-9X / AMRAAM air-to-air missile (z in [-1.9, 1.6], r = 0.10)."""
    b = PropBuilder()
    # Aerodynamic main tube + tapered aft boat-tail
    b.add_loft_z([
        (-1.35, 0.0, 0.098, 0.098),
        (-1.10, 0.0, 0.100, 0.100),
        ( 1.35, 0.0, 0.100, 0.100),
        ( 1.60, 0.0, 0.082, 0.082),
    ], sides=16, mat_id=WHITE)
    # Dark seeker radome/IR dome nose cone
    b.add_loft_z([
        (-1.90, 0.0, 0.016, 0.016),
        (-1.875, 0.0, 0.043, 0.043),
        (-1.76, 0.0, 0.073, 0.073),
        (-1.58, 0.0, 0.086, 0.086),
        (-1.35, 0.0, 0.098, 0.098),
    ], sides=16, mat_id=GLASS, sharp_deg=60.0)
    # Seeker collar, motor joints and cable raceway.
    for z, width, material in [(-1.77,.028,HULL_GRAY),(-1.41,.138,DARK_GRAY),
                                (-1.22,.025,HULL_GRAY),(-.49,.024,HULL_GRAY),(.92,.032,HULL_GRAY),
                                (1.41,.13,DARK_GRAY)]:
        r = .077 if z < -1.6 else .103
        b.add_loft_z([(z,0,r,r),(z+width,0,r,r)], sides=16, mat_id=material)
    b.add_box(0,-.099,.304,.044,.024,1.92,HULL_GRAY,bevel=.009)
    b.add_box(0,-.104,.707,.047,.023,.185,DARK_GRAY)
    # Live high-explosive yellow warhead band & dark motor stripe
    b.add_loft_z([(-0.88, 0.0, 0.103, 0.103), (-0.74, 0.0, 0.103, 0.103)], sides=16, mat_id=YELLOW)
    b.add_loft_z([( 0.15, 0.0, 0.103, 0.103), ( 0.27, 0.0, 0.103, 0.103)], sides=16, mat_id=DARK_GRAY)
    # Rocket exhaust throat
    b.add_loft_z([(1.54, 0.0, 0.072, 0.072), (1.62, 0.0, 0.072, 0.072)], sides=14, mat_id=BLACK)
    b.add_loft_z([(1.56,0,.091,.091),(1.603,0,.092,.092)], sides=16, mat_id=HULL_GRAY)
    # Cruciform forward guidance canards & aft stabilizing fins (45-deg X arrangement)
    for i in range(4):
        ang = (i * 0.5 + 0.25) * math.pi
        for z_back, long_, wide_ in [(1.58, 0.62, 0.40), (-0.52, 0.36, 0.25)]:
            bm = bmesh.new()
            c, s = math.cos(ang), math.sin(ang)
            nx, ny = -s * 0.014, c * 0.014
            pts_in = [
                (c * 0.08, s * 0.08, z_back),
                (c * wide_, s * wide_, z_back),
                (c * wide_, s * wide_, z_back - long_ * 0.30),
                (c * 0.08, s * 0.08, z_back - long_),
            ]
            # A clipped leading corner and thin tip on each fin.
            pts_in.insert(3, (c*wide_*.87, s*wide_*.87, z_back-long_*.49))
            v_pos = [bm.verts.new((x + nx*(1.2-math.hypot(x,y)/wide_), y + ny*(1.2-math.hypot(x,y)/wide_), z)) for x, y, z in pts_in]
            v_neg = [bm.verts.new((x - nx*(1.2-math.hypot(x,y)/wide_), y - ny*(1.2-math.hypot(x,y)/wide_), z)) for x, y, z in pts_in]
            bm.faces.new(v_pos)
            bm.faces.new(list(reversed(v_neg)))
            for k in range(len(pts_in)):
                kn = (k + 1) % len(pts_in)
                bm.faces.new((v_pos[k], v_pos[kn], v_neg[kn], v_neg[k]))
            part = extract_part(bm, DARK_GRAY, sharp_deg=45.0)
            if part:
                b.parts.append(part)
    return b.build()


def build_shard():
    """Torn skin folded around a broken stiffener."""
    b = PropBuilder()
    bm = bmesh.new()
    rows = []
    for x, y, near, far in [(-.86,.19,-.45,.31),(-.56,-.11,-.54,.70),
                            (-.28,-.04,-.77,.44),(-.12,.025,-.55,.82),
                            (.46,.16,-.71,.56),(.91,-.16,-.39,.38)]:
        rows.append([bm.verts.new((x,y+dy,z)) for dy,z in
                     [(0,near),(.07,far),(.025,far),(-.045,near)]])
    for a,c in zip(rows,rows[1:]):
        for i in range(4):
            bm.faces.new((a[i-1],a[i],c[i],c[i-1]))
    bm.faces.new(rows[0])
    bm.faces.new(rows[-1])
    b.parts.append(extract_part(bm,TRIM,sharp_deg=28))
    b.add_box(-.31,-.033,-.074,.095,.098,1.07,DARK_GRAY,rot_x=-.053)
    return b.build()


def build_box():
    """Architectural building block (x,z in [-0.5,0.5], y in [-0.3,1.0]) with rooftop parapet rim."""
    b = PropBuilder()
    # Main wall body (leaves slight parapet recess at top)
    b.add_box(0.0, 0.33, 0.0, 1.0, 1.26, 1.0, WALL)
    # Crisp roof parapet coping walls & recessed dark tar-gravel roof deck
    b.add_box(0.0, 0.96, 0.0, 0.94, 0.04, 0.94, DARK_GRAY)
    for sx in (-0.47, 0.47):
        b.add_box(sx, 0.98, 0.0, 0.06, 0.04, 1.0, TRIM)
    for sz in (-0.47, 0.47):
        b.add_box(0.0, 0.98, sz, 0.88, 0.04, 0.06, TRIM)
    # This block also stands in for containers, trucks and the radar pedestal.
    # Reinforce the corners without permanently attaching rooftop machinery.
    for x in (-.49,.49):
        for z in (-.49,.49):
            b.add_box(x,.34,z,.042,1.28,.042,TRIM)
    return b.build()


def build_house():
    """Sculpted Nordic/European house (x,z in [-0.5,0.5], y in [-0.3,1.0]) with overhanging eaves,
    foundation plinth, pitched roof ridge cap, and chimney stack."""
    b = PropBuilder()
    # Stone/concrete foundation plinth
    b.add_box(0.0, -0.14, 0.0, 1.02, 0.32, 1.02, CONCRETE)
    # Main painted walls (mat 11 gets procedural recessed windows + warm night lights!)
    b.add_box(0.0, 0.34, 0.0, 0.98, 0.70, 0.98, WALL)
    # Triangular gable end walls along X = ±0.49
    bm = bmesh.new()
    for sx in (-0.49, 0.49):
        v0 = bm.verts.new((sx, 0.69, -0.49))
        v1 = bm.verts.new((sx, 0.69,  0.49))
        v2 = bm.verts.new((sx, 0.96,  0.00))
        bm.faces.new((v0, v1, v2) if sx > 0 else (v1, v0, v2))
    part = extract_part(bm, WALL, sharp_deg=35.0)
    if part:
        b.parts.append(part)
    # Sculpted overhanging pitched roof slopes (with real thickness & overhanging eaves, capped at y <= 1.0!)
    bm = bmesh.new()
    ov_x = 0.54
    ov_z = 0.55
    eave_y = 0.65
    peak_y = 0.955
    thick = 0.035
    for side in (-1.0, 1.0):
        p0 = Vector((-ov_x, eave_y, side * ov_z))
        p1 = Vector(( ov_x, eave_y, side * ov_z))
        p2 = Vector(( ov_x, peak_y, 0.0))
        p3 = Vector((-ov_x, peak_y, 0.0))
        up = Vector((0.0, thick, 0.0))
        top = [bm.verts.new(p + up) for p in (p0, p1, p2, p3)]
        bot = [bm.verts.new(p) for p in (p0, p1, p2, p3)]
        bm.faces.new(top if side > 0 else list(reversed(top)))
        bm.faces.new(list(reversed(bot)) if side > 0 else bot)
        for i in range(4):
            j = (i + 1) % 4
            bm.faces.new((top[i], top[j], bot[j], bot[i]) if side < 0 else (top[j], top[i], bot[i], bot[j]))
    part = extract_part(bm, ROOF, sharp_deg=35.0)
    if part:
        b.parts.append(part)
    # Roof ridge beam + neat chimney stack (all <= 1.0)
    b.add_box(0.0, 0.985, 0.0, 1.09, 0.03, 0.065, ROOF)
    b.add_box(0.24, 0.90, 0.14, 0.11, 0.19, 0.11, BRICK)
    b.add_box(.24,.982,.14,.133,.035,.133,DARK_GRAY)
    # Contrasting bargeboards, eaves, stoop and sheltered front entrance.
    for side in (-1,1):
        b.add_box(0,.65,side*.54,1.08,.044,.024,WHITE)
        for end in (-1,1):
            b.add_box(end*.539,.807,side*.275,.019,.052,.628,WHITE,rot_x=side*.506)
    b.add_box(-.19,.263,-.496,.158,.526,.027,WHITE)
    b.add_box(-.19,.244,-.515,.124,.488,.018,DARK_GRAY)
    b.add_box(-.19,-.09,-.542,.21,.4,.121,TRIM)
    b.add_box(-.19,.545,-.54,.23,.033,.146,ROOF,rot_x=-.19)
    return b.build()


def build_mast():
    """Smooth 16-sided tapered tubular wind-turbine tower (y in [-0.07, 1.0], r=0.025 -> 0.013)."""
    b = PropBuilder()
    b.add_cylinder(0.0, -0.07, 1.00, 0.0, 0.025, 0.013, 16, TURBINE)
    # Base anchor foundation flange & lower service door collar
    b.add_cylinder(0.0, -0.07, 0.03, 0.0, 0.036, 0.032, 16, TRIM)
    b.add_cylinder(0.0, 0.97, 1.00, 0.0, 0.017, 0.017, 16, TRIM)
    for y in (.31,.62,.84):
        radius = .025-.012*y+.00055
        b.add_cylinder(0,y,y+.003,0,radius,radius,16,TRIM)
    b.add_box(0,.039,-.0245,.012,.020,.002,TRIM)
    b.add_box(0,.038,-.0257,.009,.017,.001,DARK_GRAY)
    b.add_box(0,.032,-.03,.024,.002,.013,YELLOW)
    for x in (-.011,.011):
        b.add_box(x,.017,-.033,.0017,.032,.0017,TRIM)
    return b.build()


def build_rotor():
    """Aerodynamic wind-turbine nose spinner + 3 tapered airfoil blades with red aviation warning tips."""
    b = PropBuilder()
    # Aerodynamic bullet nose spinner cone facing +Z
    b.add_loft_z([
        (-0.04, 0.0, 0.042, 0.042),
        ( 0.02, 0.0, 0.046, 0.046),
        ( 0.09, 0.0, 0.032, 0.032),
        ( 0.14, 0.0, 0.008, 0.008),
    ], sides=14, mat_id=TURBINE, sharp_deg=55.0)
    b.add_loft_z([(-.028,0,.047,.047),(-.012,0,.047,.047)],14,TRIM)
    b.add_loft_z([(.124,0,.018,.018),(.141,0,.011,.011),(.146,0,.003,.003)],12,DARK_RED)
    # 3 sculpted tapered blades with authentic red warning tip bands (last 18% of blade!)
    for i in range(3):
        ang = i * 2.0 * math.pi / 3.0
        ca, sa = math.cos(ang), math.sin(ang)
        def add_blade_seg(r_stations, mat_id):
            bm = bmesh.new()
            rings = []
            for r, w_le, w_te, thick, twist in r_stations:
                ct, st = math.cos(twist), math.sin(twist)
                # 6-point streamlined airfoil loop around blade span axis
                sec = [
                    ( w_le,  0.0),
                    ( w_le * 0.3,  thick),
                    (-w_te * 0.4,  thick * 0.7),
                    (-w_te,  0.0),
                    (-w_te * 0.4, -thick * 0.45),
                    ( w_le * 0.3, -thick * 0.75),
                ]
                ring = []
                for lx, lz in sec:
                    # Apply aerodynamic pitch twist around radial axis
                    rx = lx * ct - lz * st
                    rz = lx * st + lz * ct
                    # Rotate blade by `ang` in XY plane
                    wx = rx * ca - r * sa
                    wy = rx * sa + r * ca
                    ring.append(bm.verts.new((wx, wy, rz)))
                rings.append(ring)
            n = len(rings[0])
            for r0, r1 in zip(rings, rings[1:]):
                for k in range(n):
                    kn = (k + 1) % n
                    bm.faces.new((r0[k], r1[k], r1[kn], r0[kn]))
            bm.faces.new(list(reversed(rings[0])))
            bm.faces.new(rings[-1])
            part = extract_part(bm, mat_id, sharp_deg=48.0)
            if part:
                b.parts.append(part)

        add_blade_seg([(.029,.020,.020,.020,.28),(.068,.022,.022,.022,.25)], TRIM)
        add_blade_seg([
            (0.064, 0.018, 0.018, 0.016, 0.25),
            (0.18, 0.034, 0.044, 0.014, 0.20),
            (0.52, 0.022, 0.030, 0.009, 0.12),
            (0.82, 0.013, 0.018, 0.005, 0.06),
        ], TURBINE)
        add_blade_seg([
            (0.82, 0.013, 0.018, 0.005, 0.06),
            (.865,.012,.017,.0048,.054),
        ], DARK_RED)
        add_blade_seg([
            (.865,.012,.017,.0048,.054),(.917,.010,.014,.004,.046),
        ], TURBINE)
        add_blade_seg([
            (.917,.010,.014,.004,.046),(.978,.007,.010,.003,.036),
            (1.00, .001,.008,.0018,.03),
        ], DARK_RED)
    return b.build()


def build_hangar():
    """Reinforced Military Hardened Aircraft Shelter (x,z in [-0.5,0.5], y in [-0.1,1.0])
    with smooth corrugated arch, 6 external structural blast ribs, side buttresses & blast doors."""
    b = PropBuilder()
    bays = 18

    def arch_pt(k, x, scale_in=1.0):
        a = k / bays * math.pi
        return Vector((x, max(-0.1, (math.sin(a) ** 0.72) * 0.94 * scale_in), math.cos(a) * 0.49 * scale_in))

    # Main corrugated steel arch shell
    bm = bmesh.new()
    for k in range(bays):
        v0 = bm.verts.new(arch_pt(k,  0.50))
        v1 = bm.verts.new(arch_pt(k, -0.50))
        v2 = bm.verts.new(arch_pt(k + 1, -0.50))
        v3 = bm.verts.new(arch_pt(k + 1,  0.50))
        bm.faces.new((v0, v1, v2, v3))
    part = extract_part(bm, CORRUGATED, sharp_deg=45.0)
    if part:
        b.parts.append(part)

    # 6 External structural concrete/steel blast ribs wrapping over the arch
    bm = bmesh.new()
    for rx in (-0.49, -0.294, -0.098, 0.098, 0.294, 0.49):
        hw = 0.018
        for k in range(bays):
            o0 = arch_pt(k, rx - hw, 1.03)
            o1 = arch_pt(k, rx + hw, 1.03)
            o2 = arch_pt(k + 1, rx + hw, 1.03)
            o3 = arch_pt(k + 1, rx - hw, 1.03)
            i0 = arch_pt(k, rx - hw, 0.995)
            i1 = arch_pt(k, rx + hw, 0.995)
            i2 = arch_pt(k + 1, rx + hw, 0.995)
            i3 = arch_pt(k + 1, rx - hw, 0.995)
            vo = [bm.verts.new(p) for p in (o0, o1, o2, o3)]
            vi = [bm.verts.new(p) for p in (i0, i1, i2, i3)]
            bm.faces.new((vo[0], vo[3], vo[2], vo[1]))
            bm.faces.new((vi[0], vo[0], vo[3], vi[3]))
            bm.faces.new((vo[1], vi[1], vi[2], vo[2]))
    part = extract_part(bm, TRIM, sharp_deg=35.0)
    if part:
        b.parts.append(part)

    # Angled side concrete blast buttresses + rooftop exhaust cupola
    for sz in (-0.49, 0.49):
        b.add_box(0.0, 0.08, sz, 1.00, 0.36, 0.08, TRIM)
    b.add_box(0.0, 0.96, 0.0, 0.14, 0.08, 0.12, TRIM)

    # Recessed sliding armored hangar doors at both ends (x = ±0.475)
    bm = bmesh.new()
    for sx in (-0.475, 0.475):
        foot = bm.verts.new((sx, 0.0, 0.0))
        ring = [bm.verts.new(arch_pt(k, sx, 0.985)) for k in range(bays + 1)]
        for k in range(bays):
            if sx > 0:
                bm.faces.new((ring[k], ring[k + 1], foot))
            else:
                bm.faces.new((ring[k + 1], ring[k], foot))
    part = extract_part(bm, DOOR, sharp_deg=35.0)
    if part:
        b.parts.append(part)
    for end in (-1, 1):
        # Recessed clerestory, steel door tracks and inset pedestrian door.
        b.add_box(end*.484,.724,0,.025,.137,.514,GLASS)
        for y in (.644,.806):
            b.add_box(end*.492,y,0,.037,.036,.568,TRIM)
        for i in range(-4,5):
            b.add_box(end*.498,.728,i*.064,.019,.142,.009,TRIM)
        b.add_box(end*.49,.576,0,.04,.045,.757,DARK_GRAY)
        for i in range(-3,4):
            b.add_box(end*.483,.28,i*.126,.016,.56,.012,TRIM)
        b.add_box(end*.49,.096,-.314,.018,.192,.076,DARK_GRAY)
        b.add_box(end*.502,.153,-.314,.012,.026,.057,YELLOW)
    for side in (-1,1):
        for x in (-.39,-.196,0,.196,.39):
            b.add_box(x,.15,side*.509,.07,.45,.055,TRIM,rot_x=-side*.157)
        b.add_box(side*.049,.968,0,.012,.04,.132,DARK_GRAY)
    b.add_box(0,.994,0,.175,.012,.149,CORRUGATED)
    return b.build()


def build_radar_panel():
    """Military phased-array / early-warning radar panel (unit [-0.5..0.5, 0..1, -0.5..0.5])
    with structural steel backing frame, dipole rib grid, and aviation hazard stripe top."""
    b = PropBuilder()
    # Main steel backing panel
    b.add_box(0.0, 0.45, -0.10, 0.96, 0.88, 0.32, DARK_GRAY, bevel=0.03)
    # Beveled metallic perimeter frame
    for sx in (-0.46, 0.46):
        b.add_box(sx, 0.45, 0.12, 0.08, 0.90, 0.24, TRIM)
    for sy in (0.04, 0.86):
        b.add_box(0.0, sy, 0.12, 0.98, 0.08, 0.24, TRIM)
    # Horizontal radar emitter ribs across the front face (+Z)
    for k in range(5):
        y = 0.16 + k * 0.15
        b.add_box(0.0, y, 0.18, 0.84, 0.045, 0.14, WHITE)
    # Rear cross-truss ribs (-Z)
    for sx in (-0.28, 0.0, 0.28):
        b.add_box(sx, 0.45, -0.32, 0.07, 0.82, 0.18, TRIM)
    # Diagonal trusses span the rear uprights. Keep the perimeter inside
    # a single sector so the outer panels still detach cleanly.
    for sign in (-1,1):
        for y in (.25,.65):
            angle = sign * (.65 if y < .45 else -.65)
            b.add_box(sign*.14,y,-.365,.044,.46,.104,TRIM,rot_z=angle)
        b.add_box(sign*.14,.45,.246,.021,.738,.083,HULL_GRAY)
        b.add_box(sign*.33,.948,.01,.101,.104,.431,WHITE)
        b.add_box(sign*.32,.126,-.281,.153,.177,.284,DARK_GRAY)
    for y in (.24,.39,.54,.69):
        b.add_box(0,y,.131,.825,.021,.155,TRIM)
    # High-visibility orange-red aviation warning header bar on top
    b.add_box(0.0, 0.95, 0.0, 1.0, 0.10, 0.42, DARK_RED, bevel=0.02)
    return b.build()


# House fronts face -Z. The placement pass turns this side towards the street.
SIDING, BRICK, WINDOW, SHUTTER, CONCRETE, TARMAC, BARRIER, SOFFIT = range(28,36)


def gable(b, x, z, width, depth, eaves, ridge, mat=WALL, axis=0):
    """Prismatic gable with an overhanging pitched roof. Rotate for a cross wing."""
    def point(a,y,c):
        return (x+c, y, z+a) if axis else (x+a,y,z+c)

    def extrusion(section, length, material):
        bm = bmesh.new()
        ends = [[bm.verts.new(point(sign*length/2,y,c)) for c,y in section] for sign in (-1,1)]
        for row in ends:
            bm.faces.new(row)
        a,c = ends
        for i in range(len(a)):
            bm.faces.new((a[i-1],a[i],c[i],c[i-1]))
        b.parts.append(extract_part(bm,material))

    d = depth/2
    extrusion([(-d,.015),(d,.015),(d,eaves),(0,ridge),(-d,eaves)],width,mat)
    y = eaves-.08*(ridge-eaves)
    extrusion([(-d*1.08,y),(0,ridge),(d*1.08,y),(d*1.08,y+.03),
               (0,ridge+.03),(-d*1.08,y+.03)],width+.046,ROOF)
    for side in (-1,1):
        a,breadth = (width+.046,.016) if not axis else (.016,width+.046)
        b.add_box(*point(0,y,side*d*1.08),a,.047,breadth,SOFFIT)


def foundation(b):
    b.add_box(0,-.183,0,.996,.442,.996,CONCRETE)


def entry(b, x, z, top=.5):
    b.add_box(x,top/2,z,.135,top,.035,SOFFIT)
    b.add_box(x,top*.47,z-.022,.106,top*.94,.022,SHUTTER)
    b.add_box(x,top*.71,z-.036,.078,top*.21,.014,WINDOW)
    b.add_box(x,-.06,z-.04,.208,.26,.136,CONCRETE)


def build_dormer():
    """Timber house with a projecting cross gable and covered veranda."""
    b = PropBuilder()
    foundation(b)
    gable(b,0,.058,.97,.866,.587,.963)
    gable(b,.201,-.287,.477,.376,.608,.817,axis=1)
    entry(b,-.194,-.386,.394)
    b.add_box(-.218,.427,-.474,.442,.046,.223,ROOF,rot_x=-.24)
    b.add_box(-.218,.064,-.464,.43,.048,.221,SOFFIT)
    for x in (-.406,-.025):
        b.add_box(x,.239,-.544,.024,.357,.026,SOFFIT)
    for x in (-.472,.472):
        b.add_box(x,.312,.484,.033,.566,.029,SOFFIT)
    b.add_box(.213,.89,.172,.088,.21,.091,BRICK)
    b.add_box(.213,.984,.172,.106,.031,.104,DARK_GRAY)
    return b.build()


def build_hip():
    """Low brick bungalow, hipped roof, deep fascia and recessed front door."""
    b = PropBuilder()
    foundation(b)
    b.add_box(0,.353,0,.98,.656,.98,BRICK)
    b.add_box(0,.676,0,1.076,.057,1.078,SOFFIT)
    bm = bmesh.new()
    base = [bm.verts.new((x,.698,z)) for x,z in [(-.54,-.54),(.54,-.54),(.54,.54),(-.54,.54)]]
    left,right = [bm.verts.new((x,.984,0)) for x in (-.235,.235)]
    bm.faces.new((base[0],base[1],right,left))
    bm.faces.new((base[1],base[2],right))
    bm.faces.new((base[2],base[3],left,right))
    bm.faces.new((base[3],base[0],left))
    bm.faces.new(base)
    b.parts.append(extract_part(bm,ROOF,sharp_deg=16))
    b.add_box(0,.983,0,.493,.033,.031,ROOF)
    entry(b,-.207,-.506,.486)
    b.add_box(-.207,.522,-.543,.244,.034,.151,SOFFIT)
    for x in (-.466,.466):
        b.add_box(x,.349,-.499,.024,.645,.021,DARK_GRAY)
    b.add_box(.27,.876,.154,.089,.215,.099,BRICK)
    return b.build()


def build_barn():
    """Long board-sided farm building with sliding doors and a ridge vent."""
    b = PropBuilder()
    foundation(b)
    gable(b,0,0,.98,.96,.611,.948,SIDING)
    for x in (-.425,-.15,.15,.425):
        b.add_box(x,.321,-.491,.019,.585,.027,SOFFIT)
    for x in (-.285,.285):
        b.add_box(x,.27,-.501,.228,.504,.031,SHUTTER)
        b.add_box(x,.543,-.517,.268,.024,.019,SOFFIT)
        b.add_box(x,.423,-.52,.184,.073,.013,WINDOW)
    for end in (-.49,.49):
        b.add_box(end,.704,0,.019,.118,.165,SHUTTER)
    b.add_box(0,.971,0,.72,.055,.091,DARK_GRAY)
    return b.build()


def build_works():
    """Industrial hall with raised clerestory, loading bays and steel flues."""
    b = PropBuilder()
    foundation(b)
    gable(b,0,0,.981,.97,.712,.804,SIDING)
    b.add_box(0,.845,0,.774,.139,.264,WINDOW)
    b.add_box(0,.932,0,.805,.045,.30,ROOF)
    for x in (-.36,-.18,0,.18,.36):
        b.add_box(x,.846,0,.017,.155,.275,TRIM)
        b.add_box(x,.471,-.49,.164,.361,.024,SHUTTER)
        b.add_box(x,.323,-.516,.127,.144,.038,DARK_GRAY)
        b.add_box(x,.506,-.513,.135,.063,.017,WINDOW)
    b.add_box(0,.144,-.502,.94,.267,.098,CONCRETE)
    b.add_box(0,.664,-.527,.94,.028,.143,TRIM)
    # North light strip and the single rear delivery entrance.
    b.add_box(.132,.524,.489,.611,.118,.016,WINDOW)
    b.add_box(-.309,.232,.488,.177,.428,.021,SHUTTER)
    b.add_box(-.309,.465,.517,.211,.024,.094,DARK_GRAY)
    for x in (-.41,.41):
        b.add_cylinder(x,.735,.99,.274,.021,.021,8,DARK_GRAY)
    return b.build()


def build_flats():
    """Brick apartment block with stacked balconies, stairwell and lift housing."""
    b = PropBuilder()
    foundation(b)
    b.add_box(0,.461,0,.97,.889,.935,BRICK)
    b.add_box(0,.901,0,1,.041,.968,SOFFIT)
    b.add_box(0,.925,0,.959,.029,.927,ROOF)
    b.add_box(-.088,.956,.121,.19,.085,.224,TRIM)
    b.add_box(.226,.948,-.166,.177,.054,.107,DARK_GRAY)
    b.add_box(-.123,.463,-.476,.112,.88,.084,SOFFIT)
    b.add_box(-.123,.449,-.523,.077,.852,.021,WINDOW)
    for x in (-.34,.265):
        for floor in range(3):
            y = .123+.259*floor
            b.add_box(x,y,-.492,.217,.024,.128,SOFFIT)
            b.add_box(x,y+.051,-.551,.215,.089,.013,TRIM)
            for dx in (-.101,.101):
                b.add_box(x+dx,y+.052,-.497,.013,.087,.108,TRIM)
    return b.build()


def build_shop():
    """Low retail unit with a glazed frontage, sign fascia, awning and plant."""
    b = PropBuilder()
    foundation(b)
    b.add_box(0,.43,0,.985,.80,.951,SIDING)
    b.add_box(0,.36,-.478,.933,.521,.026,WINDOW)
    for x in (-.46,-.31,-.158,0,.158,.31,.46):
        b.add_box(x,.356,-.498,.014,.545,.018,SOFFIT)
    b.add_box(0,.705,-.487,.997,.171,.071,TRIM)
    b.add_box(0,.607,-.524,1.01,.04,.143,ROOF,rot_x=-.36)
    b.add_box(0,.838,0,1.03,.057,1.015,SOFFIT)
    b.add_box(0,.868,0,.982,.033,.965,ROOF)
    # Staff entrance, ventilation louvres and a continuous band of side windows.
    b.add_box(.256,.25,.482,.191,.464,.036,SOFFIT)
    b.add_box(.256,.247,.503,.163,.436,.017,SHUTTER)
    b.add_box(.256,.507,.529,.233,.035,.126,DARK_GRAY)
    b.add_box(-.252,.497,.481,.173,.206,.031,SHUTTER)
    b.add_box(-.249,.186,.51,.245,.31,.152,CONCRETE)
    for side in (-1,1):
        b.add_box(side*.495,.507,-.093,.015,.187,.624,WINDOW)
        b.add_box(side*.506,.622,-.093,.048,.03,.68,SOFFIT)
        b.add_box(side*.453,.435,.486,.018,.792,.027,BARRIER)
    for x in (-.253,.30):
        b.add_box(x,.938,.13,.159,.119,.201,CONCRETE)
        b.add_box(x,.963,.13,.165,.053,.212,DARK_GRAY)
    return b.build()


def build_span():
    """One bridge bay. Local x follows the road, y is in metres, z spans the deck."""
    b = PropBuilder()
    b.add_box(0,-.325,0,1,.56,1,CONCRETE)
    b.add_box(0,-.025,0,1,.05,.855,TARMAC)
    for side in (-1,1):
        b.add_box(0,.056,side*.466,1,.209,.081,CONCRETE)
        b.add_box(0,.977,side*.472,1,.149,.018,BARRIER)
        b.add_box(0,.605,side*.472,1,.122,.016,BARRIER)
        for i in range(12):
            b.add_box((i+.5)/12-.5,.534,side*.472,.004,.913,.013,BARRIER)
        for z in (.14,.378):
            b.add_box(0,-1.035,side*z,1,.883,.041,DARK_GRAY)
            b.add_box(0,-1.501,side*z,1,.117,.081,BARRIER)
    b.add_box(-.498,.006,0,.003,.012,.849,DARK_GRAY)
    return b.build()


def build_pier():
    b = PropBuilder()
    b.add_box(0,.08,0,1,.24,.89,CONCRETE)
    for side in (-1,1):
        b.add_box(0,.52,side*.282,.6,.81,.192,CONCRETE,bevel=.043)
        b.add_box(0,.953,side*.282,.63,.094,.237,DARK_GRAY)
    b.add_box(0,.872,0,.89,.136,.977,CONCRETE,bevel=.019)
    return b.build()


def build_tower():
    """Air traffic control cab, perimeter catwalk and antenna farm."""
    b = PropBuilder()
    b.add_box(0,.039,0,.81,.128,.86,CONCRETE,bevel=.014)
    b.add_box(0,.414,0,.56,.667,.55,CONCRETE,bevel=.026)
    b.add_box(.21,.399,.242,.234,.682,.238,SIDING)
    for i in range(7):
        b.add_box(-.095,.141+i*.085,-.276,.249,.033,.014,WINDOW)
    # Faceted, outward-slanted glazing.
    b.add_cylinder(0,.689,.769,0,.31,.454,8,SOFFIT,sharp_deg=28.)
    b.add_cylinder(0,.765,.787,0,.543,.543,8,CONCRETE)
    b.add_cylinder(0,.786,.866,0,.389,.476,8,WINDOW,sharp_deg=28.)
    for i in range(8):
        a = i*math.pi/4
        x,z = math.cos(a),math.sin(a)
        b.add_box(.431*x,.826,.431*z,.02,.128,.02,SOFFIT,rot_y=-a,rot_z=-.827)
        b.add_cylinder(.519*x,.784,.814,.519*z,.007,.007,6,BARRIER)
        b.add_box(.479*math.cos(a+.393),.814,.479*math.sin(a+.393),.009,.004,.402,BARRIER,rot_y=-a-.393)
    b.add_cylinder(0,.866,.885,0,.541,.515,8,DARK_GRAY)
    b.add_box(0,.899,0,.37,.036,.32,SOFFIT)
    b.add_sphere(.081,.931,0,.071,.028,.071,WHITE)
    for x,z,h in [(-.21,.04,.992),(.32,.08,.959),(-.13,-.305,.934)]:
        b.add_cylinder(x,.878,h,z,.01,.004,6,BARRIER)
        b.add_box(x,h,z,.021,.01,.021,DARK_RED)
    return b.build()


def build_tanker():
    """Three-axle refueller, in units of 2.6 x 3.4 x 8.8 m."""
    b = PropBuilder()
    b.add_box(0,.265,0,.776,.144,.963,DARK_GRAY)
    b.add_box(0,.5,-.35,.93,.587,.253,SIDING,bevel=.046)
    b.add_box(0,.683,-.366,.942,.241,.234,WINDOW,bevel=.035)
    b.add_box(0,.818,-.352,.935,.052,.247,SOFFIT,bevel=.012)
    b.add_box(0,.394,-.481,.547,.162,.024,BLACK)
    b.add_box(0,.245,-.476,.964,.102,.041,BARRIER)
    b.add_box(0,.86,-.347,.253,.061,.041,YELLOW)
    for side in (-1,1):
        b.add_box(side*.377,.365,-.479,.137,.08,.024,WHITE)
        b.add_box(side*.465,.689,-.283,.028,.27,.012,SOFFIT)
        b.add_box(side*.351,.282,.487,.18,.067,.017,DARK_RED)
    b.add_loft_z([(-.22,.6,.317,.193),(-.19,.6,.471,.276),(.43,.6,.471,.276),(.481,.6,.32,.201)],16,SOFFIT)
    for z in (-.122,.088,.332):
        b.add_loft_z([(z-.009,.6,.48,.283),(z+.009,.6,.48,.283)],16,BARRIER)
        b.add_cylinder(0,.851,.914,z,.093,.093,10,DARK_GRAY)
    b.add_box(0,.917,.092,.271,.027,.536,BARRIER)
    for z in (-.339,.176,.35):
        for side in (-1,1):
            # Axles run along X. Rotate the wheel meshes before export.
            for x,width,r,material in [(.427,.149,.153,BLACK),(.492,.046,.078,BARRIER)]:
                bm = bmesh.new()
                bmesh.ops.create_cone(bm,cap_ends=True,segments=12,radius1=r,radius2=r,depth=width)
                for v in bm.verts:
                    u,h,d = v.co
                    v.co = (side*x+d,.152+h,z+u*.386)
                b.parts.append(extract_part(bm,material))
    return b.build()


def build_container():
    b = PropBuilder()
    b.add_box(0,.50,0,.99,.953,.954,SIDING)
    for side in (-1,1):
        for i in range(23):
            b.add_box((i-11)*.043,.493,side*.482,.017,.922,.038,TRIM)
        for y in (.028,.957):
            b.add_box(0,y,side*.479,1,.05,.052,TRIM)
        for z in (-.23,.23):
            b.add_box(side*.494,.484,z,.012,.88,.428,SHUTTER)
            b.add_box(side*.503,.484,z,.007,.898,.021,BARRIER)
    return b.build()


def build_church():
    """Timber nave, transept, tall lancets and a copper belfry."""
    b = PropBuilder()
    b.add_box(0,-.077,0,.946,.21,.537,CONCRETE)
    gable(b,.045,0,.865,.49,.263,.442,SIDING)
    gable(b,.132,0,.836,.266,.258,.425,SIDING,axis=1)
    for side in (-1,1):
        for x in (-.242,-.143,-.045,.339,.426):
            b.add_box(x,.153,side*.247,.047,.165,.018,SOFFIT)
            b.add_box(x,.152,side*.257,.032,.144,.008,WINDOW)
            b.add_box(x,.151,side*.264,.004,.152,.007,SOFFIT)
        b.add_box(.132,.156,side*.424,.089,.161,.014,WINDOW)
        b.add_box(-.39,.292,side*.151,.211,.537,.024,SOFFIT)
    b.add_box(-.394,.299,0,.212,.611,.31,SIDING)
    b.add_box(-.394,.583,0,.232,.054,.336,SOFFIT)
    b.add_box(-.394,.665,0,.164,.123,.241,SHUTTER)
    b.add_box(-.394,.735,0,.198,.027,.297,DARK_GRAY)
    for x in (-.47,-.32):
        for z in (-.11,.11):
            b.add_box(x,.659,z,.022,.15,.032,SOFFIT)
    b.add_cylinder(-.394,.739,.865,0,.146,.039,8,DARK_GRAY,sharp_deg=25.)
    b.add_cylinder(-.394,.856,.967,0,.042,.006,8,DARK_GRAY)
    b.add_box(-.394,.966,0,.008,.066,.013,YELLOW)
    b.add_box(-.394,.978,0,.008,.008,.071,YELLOW)
    return b.build()


def build_lookout():
    b = PropBuilder()
    b.add_box(0,.335,0,.634,.836,.634,SIDING)
    for i in range(4):
        a = i*math.pi/2
        x,z = math.cos(a),math.sin(a)
        for y in (.182,.379,.568):
            b.add_box(.32*x,y,.32*z,.019,.082,.226,WINDOW,rot_y=-a)
        for t in (-.307,.307):
            b.add_box(.312*x+t*z,.347,.312*z-t*x,.036,.77,.036,SOFFIT)
    b.add_box(0,.701,0,.976,.06,.976,SOFFIT)
    b.add_box(0,.782,0,.806,.133,.806,WINDOW)
    for side in (-1,1):
        for t in (-.391,-.127,.127,.391):
            b.add_box(side*.407,.781,t,.036,.144,.028,SOFFIT)
            b.add_box(t,.781,side*.407,.028,.144,.036,SOFFIT)
    b.add_box(0,.86,0,.968,.032,.968,SOFFIT)
    b.add_cylinder(0,.872,.994,0,.532,.016,8,ROOF,sharp_deg=15.)
    return b.build()


BARK, FOLIAGE = 36, 37


def crown(b, x, y, z, rx, ry, rz, subdivisions):
    bm = bmesh.new()
    bmesh.ops.create_icosphere(bm, subdivisions=subdivisions, radius=1)
    for i, v in enumerate(bm.verts):
        a,h,c = v.co * (1+.155*math.sin(395*x+384*z+i*31.87))
        v.co = (x+a*rx,y+h*ry,z+c*rz)
    b.parts.append(extract_part(bm,FOLIAGE,sharp_deg=88.))


def build_rowan():
    """Forked deciduous street tree with an uneven, broken crown."""
    b = PropBuilder()
    b.add_cylinder(0,-.077,.56,0,.033,.012,7,BARK)
    for i in range(6):
        a = i*2.4
        x,z = math.cos(a),math.sin(a)
        y = .477+.061*i
        b.add_box(x*.115,y-.122,z*.115,.024,.361,.024,BARK,rot_y=-a,rot_z=-.731)
        crown(b,x*.229,y,z*.229,.237,.194,.232,2)
    crown(b,.033,.751,-.04,.332,.213,.317,2)
    return b.build()


def build_hedge():
    b = PropBuilder()
    for i in range(7):
        crown(b,(i-3)*.14,.383+.052*math.sin(i*21),.056*math.cos(i*13),.125,.56,.431,1)
    return b.build()


PROPS = [build_missile, build_shard, build_box, build_house, build_mast,
         build_rotor, build_hangar, build_radar_panel, build_dormer, build_hip,
         build_barn, build_works, build_flats, build_shop, build_span, build_pier,
         build_tower, build_tanker, build_container, build_church, build_lookout, build_rowan, build_hedge]


def records(path):
    data = path.read_bytes()
    count, = struct.unpack_from("<I", data)
    offset = 4
    result = []
    for _ in range(count):
        _, corners = struct.unpack_from("<fI", data, offset)
        end = offset + 8 + DTYPE.itemsize * corners
        result.append(data[offset:end])
        offset = end
    assert offset == len(data)
    return result


def write(path, models):
    path.write_bytes(struct.pack("<I", len(models)) + b"".join(models))


def main():
    aircraft, scenery, *names = sys.argv[sys.argv.index("--") + 1:]
    aircraft, scenery = Path(aircraft), Path(scenery)
    roster = [builder.__name__.removeprefix("build_") for builder in PROPS]
    selected = names or ["carrier", *roster]
    if unknown := set(selected) - {"carrier", *roster}:
        raise ValueError(f"Unknown models: {sorted(unknown)}")
    if "carrier" in selected:
        jets = records(aircraft)
        assert len(jets) == 13
        clear_scene()
        jets[12] = pack_static(build_carrier())
        print(f"Carrier: {(len(jets[12])-8)//84} triangles")
        write(aircraft, jets)
    if set(selected).intersection(roster):
        models = [None]*len(PROPS) if set(roster).issubset(selected) else records(scenery)
        assert len(models) == len(PROPS)
        for i, name in enumerate(roster):
            if name in selected:
                clear_scene()
                model = PROPS[i]()
                scale = 2.0 if name in ("missile","span") else 1.0
                assert np.abs(model["v"]).max() <= scale + 1e-5, name
                models[i] = pack_static(model, scale_override=scale)
                print(f"{name}: {len(model['v'])} triangles")
        write(scenery, models)


if __name__ == "__main__":
    main()
