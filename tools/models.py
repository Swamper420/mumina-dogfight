"""The aircraft and the carrier: triangles from blend_to_npz.py -> assets/models.bin."""
import struct, sys
from pathlib import Path
import numpy as np

from surfaces import Model, hinges
from fighters import FIGHTERS

PLANES = ["f15", "f14", "typhoon", "rafale", "f4", "mig29", "mig21", "j20"]
ADVERSARY = {"mig29", "mig21", "j20"}
MATERIAL = {"gray": 0, "tan": 0, "lt_gray": 0, "dark_gray": 1, "black": 2, "glass": 3, "red": 4,
            "Gray": 5, "Woodish": 6, "White": 7, "DarkGray": 8, "Black": 2, "DarkRed": 9, "Yellowish": 10}

def turn(a, name):
    # Forward is -z, up +y and right +x.
    x, y, z = a[:, 0], a[:, 1], a[:, 2]
    return np.stack([-x, z, y] if name in ADVERSARY else [-y, z, -x], 1)


def imported(name, planes_dir, carrier_dir):
    d = np.load(f"{carrier_dir if name == 'carrier' else planes_dir}/{name}.npz")
    v, n = turn(d["v"], name), turn(d["n"], name)
    m = np.repeat([MATERIAL[str(x)] for x in d["m"]], 3)
    if name != "carrier":
        v = v * 0.1
        lo, hi = v.min(0), v.max(0)
        v = v - [(lo[0] + hi[0]) / 2, 0, (lo[2] + hi[2]) / 2]
        # The nozzles are the dark rings at the very back.
        dark = v[m == 1]
        rear = dark[dark[:, 2] > dark[:, 2].max() - 0.5]
        right = rear[rear[:, 0] > 0.15]
        twin = np.abs(rear[:, 0]).min() > 0.1
        c = (right if twin else rear)
        mid = (c.min(0) + c.max(0)) / 2
        r = (c[:, 1].max() - c[:, 1].min()) / 2
        tip = v[np.argmax(v[:, 0])]
        wide, model = np.round(v.max(0) - v.min(0), 1), Model(v, n, m)
        hinges(name, model)
        print(f"{name}: {len(v)//3} triangles, size {wide}, nozzle x {mid[0] if twin else 0:.2f} y {mid[1]:.2f} z {c[:,2].max():.2f} r {r:.2f}, wing tip {np.round(tip,2)}, nose {v[:,2].min():.2f}")
    else:
        model = Model(v, n, m)
    return model


def packed(model):
    corners = model.v.reshape(-1, 3)
    scale = float(np.abs(corners).max())
    three = lambda a: np.repeat(a, 3, axis=0)
    rec = np.zeros(len(corners), dtype=[("p", "<i2", 3), ("m", "<i2"), ("n", "i1", 4),
                                        ("hinge", "<i2", 4), ("axis", "i1", 4), ("moves", "i1", 4)])
    rec["p"] = np.round(corners / scale * 32767)
    rec["m"] = three(model.m)
    rec["n"][:, :3] = np.round(model.n.reshape(-1, 3) * 127)
    rec["hinge"][:, :3] = np.round(three(model.hinge) / scale * 32767)
    rec["axis"][:, :3] = np.round(three(model.axis) * 127)
    # Whole degrees.
    rec["moves"] = np.round(three(model.moves))
    return struct.pack("<fI", scale, len(corners)) + rec.tobytes()


def existing(path):
    """Reuse the imported aircraft and carrier without the original Blender files."""
    data = path.read_bytes()
    count, = struct.unpack_from("<I", data)
    offset = 4
    records = []
    for _ in range(count):
        _, corners = struct.unpack_from("<fI", data, offset)
        end = offset + 8 + 28 * corners
        records.append(data[offset:end])
        offset = end
    assert offset == len(data) and count >= len(PLANES) + 1
    return records[:len(PLANES)], records[-1]


if __name__ == "__main__":
    if sys.argv[1] == "--refresh":
        out = Path(sys.argv[2])
        records, carrier = existing(out)
    else:
        planes_dir, carrier_dir, filename = sys.argv[1:4]
        out = Path(filename)
        records = [packed(imported(name, planes_dir, carrier_dir)) for name in PLANES]
        carrier = packed(imported("carrier", planes_dir, carrier_dir))
    records.extend(packed(create()) for create in FIGHTERS)
    records.append(carrier)
    out.write_bytes(struct.pack("<I", len(records)) + b"".join(records))
