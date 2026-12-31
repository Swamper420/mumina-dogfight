"""The supplied Miku model -> assets/miku: a full and a light mesh for missiles, a light one for bullets.

    python3 -B tools/miku.py miku_pde_with_bones.glb assets/miku

Needs NumPy and Pillow. Shape and textures stay those of the file, and so does the pose for bullets.
Missiles have the arms at the sides, or they would not fit next to each other under a wing.
"""
import io, json, struct, sys
from pathlib import Path

import numpy as np
from PIL import Image

TYPES = {5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
WIDTHS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
# Of `Corner` in client/src/gfx/assets.rs. Nothing here turns around a hinge, so the hinge has the
# place on the picture, divided by `WRAPS` because the pictures repeat.
CORNER = np.dtype([("p", "<i2", 3), ("m", "<i2"), ("n", "i1", 4), ("hinge", "<i2", 4), ("axis", "i1", 4), ("moves", "i1", 4)])
WRAPS = 4.0
# The first of four materials in model.wgsl, one for each picture.
MATERIAL = 17
# White in the last picture, for the one part without any.
PLAIN = (3, (0.08, 0.56))
# The nodes of both upper arms, and by how many degrees to lower them.
ARMS, LOWER = (40, 64), 54


class File:
    def __init__(self, path):
        data = path.read_bytes()
        assert data[:4] == b"glTF"
        size, = struct.unpack_from("<I", data, 12)
        self.json, self.bytes = json.loads(data[20:20 + size]), data[28 + size:]

    def view(self, i):
        view = self.json["bufferViews"][i]
        start = view.get("byteOffset", 0)
        return self.bytes[start:start + view["byteLength"]], view.get("byteStride")

    def numbers(self, i):
        a = self.json["accessors"][i]
        data, stride = self.view(a["bufferView"])
        kind, wide = np.dtype(TYPES[a["componentType"]]), WIDTHS[a["type"]]
        return np.ndarray((a["count"], wide), kind, data, a.get("byteOffset", 0),
                          (stride or kind.itemsize * wide, kind.itemsize)).copy()

    def places(self, lower=0):
        """Where each node is in the scene, with the arms lowered by so many degrees."""
        nodes, out = self.json["nodes"], {}

        def own(node):
            if "matrix" in node:
                return np.array(node["matrix"], float).reshape(4, 4).T
            x, y, z, w = node.get("rotation", [0, 0, 0, 1])
            m = np.eye(4)
            m[:3, :3] = np.array([
                [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
            ]) * node.get("scale", [1, 1, 1])
            m[:3, 3] = node.get("translation", [0, 0, 0])
            return m

        def walk(i, above):
            out[i] = above @ own(nodes[i])
            if i in ARMS:
                # Around the shoulder, in the plane that she faces out of.
                at = out[i][:3, 3].copy()
                angle = -np.sign(at[0]) * np.radians(lower)
                turn = np.eye(4)
                turn[:2, :2] = [[np.cos(angle), -np.sin(angle)], [np.sin(angle), np.cos(angle)]]
                turn[:3, 3] = at - turn[:3, :3] @ at
                out[i] = turn @ out[i]
            for child in nodes[i].get("children", []):
                walk(child, out[i])

        for root in self.json["scenes"][0]["nodes"]:
            walk(root, np.eye(4))
        return out


def triangles(file, lower=0):
    """Places, normals, places on the picture (three corners each), and the picture."""
    skin, places = file.json["skins"][0], file.places(lower)
    back = file.numbers(skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
    joints = np.array([places[i] for i in skin["joints"]]) @ back
    v, n, uv, layer = [], [], [], []
    for mesh in file.json["meshes"]:
        for part in mesh["primitives"]:
            get = lambda name: file.numbers(part["attributes"][name])
            weights = get("WEIGHTS_0").astype(float)
            weights /= weights.sum(1, keepdims=True)
            m = np.einsum("vj,vjab->vab", weights, joints[get("JOINTS_0")])
            order = file.numbers(part["indices"])[:, 0].reshape(-1, 3)
            v.append((np.einsum("vab,vb->va", m[:, :3, :3], get("POSITION")) + m[:, :3, 3])[order])
            n.append(np.einsum("vab,vb->va", m[:, :3, :3], get("NORMAL"))[order])
            material = file.json["materials"][part["material"]]["pbrMetallicRoughness"]
            if "baseColorTexture" in material:
                texture = file.json["textures"][material["baseColorTexture"]["index"]]
                here, picture = get("TEXCOORD_0").astype(float)[order], texture["source"]
                # The pictures repeat, so whole steps can go.
                here -= np.floor(here.min(1, keepdims=True))
            else:
                picture, spot = PLAIN
                here = np.broadcast_to(spot, (len(order), 3, 2)).copy()
            uv.append(here)
            layer.append(np.full(len(order), picture))
    v, n, uv, layer = map(np.concatenate, (v, n, uv, layer))
    low, high = v.min((0, 1)), v.max((0, 1))
    # One from the middle to the top. Forward is -z, so she looks back at whoever launched her.
    v = (v - (low + high) / 2) / ((high[1] - low[1]) / 2)
    n /= np.maximum(np.linalg.norm(n, axis=2, keepdims=True), 1e-9)
    return v, n, uv, layer


def lighter(v, n, uv, layer, cell):
    """Merge what is in the same small box and on the same piece of the picture."""
    flat = np.concatenate([np.floor(v / cell), np.floor(uv * 5), np.repeat(layer, 3).reshape(-1, 3, 1)], 2)
    _, group = np.unique(flat.reshape(-1, 6), axis=0, return_inverse=True)
    group = group.reshape(-1)
    count = np.bincount(group)[:, None]
    mean = lambda a: (np.stack([np.bincount(group, c) for c in a.reshape(-1, a.shape[2]).T], 1) / count)[group].reshape(a.shape)
    corners = group.reshape(-1, 3)
    keep = (corners[:, 0] != corners[:, 1]) & (corners[:, 1] != corners[:, 2]) & (corners[:, 0] != corners[:, 2])
    v, n, uv = mean(v), mean(n), mean(uv)
    n /= np.maximum(np.linalg.norm(n, axis=2, keepdims=True), 1e-9)
    return v[keep], n[keep], uv[keep], layer[keep]


def packed(v, n, uv, layer):
    scale = float(np.abs(v).max())
    assert 0 <= uv.min() and uv.max() < WRAPS
    rec = np.zeros(v.shape[0] * 3, CORNER)
    rec["p"] = np.round(v.reshape(-1, 3) / scale * 32767)
    rec["m"] = np.repeat(layer, 3) + MATERIAL
    rec["n"][:, :3] = np.round(n.reshape(-1, 3) * 127)
    rec["hinge"][:, :2] = np.round(uv.reshape(-1, 2) / WRAPS * 32767)
    return struct.pack("<fI", scale, len(rec)) + rec.tobytes()


if __name__ == "__main__":
    file, out = File(Path(sys.argv[1])), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    whole = triangles(file, LOWER)
    far = lighter(*whole, 0.07)
    light = lighter(*triangles(file), 0.07)
    print(f"{len(whole[0])} triangles, {len(far[0])} from afar, {len(light[0])} for bullets, size {np.ptp(whole[0], (0, 1)).round(2)}")
    (out / "models.bin").write_bytes(struct.pack("<I", 3) + b"".join(packed(*mesh) for mesh in (whole, far, light)))
    for i, image in enumerate(file.json["images"]):
        picture = Image.open(io.BytesIO(file.view(image["bufferView"])[0])).convert("RGB")
        picture.resize((256, 256), Image.Resampling.LANCZOS).save(out / f"{i}.jpg", quality=90, subsampling=0)
