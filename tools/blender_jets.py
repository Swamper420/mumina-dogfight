"""Build one or all aircraft in Blender. See README for the individual names.

blender -b --factory-startup --python-exit-code 1 -P tools/blender_jets.py -- assets/models.bin assets/models.bin [f16 ...]
"""
import sys
from pathlib import Path

import numpy as np

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

from jets_common import (  # noqa: E402, F401
    BLACK,
    BREAK_PLANES,
    DTYPE,
    EDGE,
    GLASS,
    METAL,
    NAV,
    PLANES,
    RED,
    SEAL,
    SKIN,
    TARGET_NOSE,
    BlenderJetBuilder,
    apply_structural_cuts,
    extract_evaluated_triangles,
    merge_parts,
    naca_thickness,
    pack_model,
    read_models_bin,
    slice_by_plane,
)
import jets_russian  # noqa: E402
import jets_stealth_naval  # noqa: E402
import jets_western  # noqa: E402

PROCEDURAL_BUILDERS = {}
PROCEDURAL_BUILDERS.update(jets_western.BUILDERS)
PROCEDURAL_BUILDERS.update(jets_stealth_naval.BUILDERS)
PROCEDURAL_BUILDERS.update(jets_russian.BUILDERS)


def main():
    argv = sys.argv[sys.argv.index("--") + 1:]
    src_bin = Path(argv[0])
    out_bin = Path(argv[1])

    _, out_records = read_models_bin(src_bin)
    assert len(out_records) == len(PLANES) + 1
    selected = argv[2:] or PLANES
    for name in selected:
        idx = PLANES.index(name)
        model = PROCEDURAL_BUILDERS[name]()

        v = model["v"]
        lo, hi = v.reshape(-1, 3).min(0), v.reshape(-1, 3).max(0)
        moved = int(np.any(model["moves"] != 0, axis=1).sum())
        nozzle_tris = int((np.abs(model["nozzle_deg"]) > 1e-4).sum())
        print(
            f"[{idx:2d}] {name:8s}: {len(v):5d} tris, size={np.round(hi - lo, 2)}, "
            f"z=[{lo[2]:6.2f}, {hi[2]:5.2f}], moving_tris={moved}, nozzle_tris={nozzle_tris}"
        )
        assert abs(lo[2] - TARGET_NOSE[name]) < 0.04, f"{name}: nose {lo[2]} != {TARGET_NOSE[name]}"
        out_records[idx] = pack_model(model)

    out_bin.write_bytes(struct.pack("<I", len(out_records)) + b"".join(out_records))
    print(f"Wrote {out_bin} ({out_bin.stat().st_size:,} bytes)")


if __name__ == "__main__":
    import struct
    main()
