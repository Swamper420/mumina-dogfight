"""Rudders, ailerons, flaps, tailplanes and wings that move.

Tailplanes, canards and the wings of the F-14 are parts of their own in the models. The others are
cut out of the wings and fins here. Every corner that moves gets a hinge, and how many degrees it
turns for each of the four controls: nose up, right wing down, nose right, and the airbrake (for
the F-14, which has none, its wings sweeping back)."""
import numpy as np

RIGHT, UP = np.array([1., 0, 0]), np.array([0, 1., 0])


def parts(p):
    """Which triangles hang together."""
    _, ids = np.unique(np.round(p, 3), axis=0, return_inverse=True)
    ids = ids.reshape(-1, 3)
    up = np.arange(ids.max() + 1)

    def top(x):
        while up[x] != x:
            up[x] = up[up[x]]
            x = up[x]
        return x

    for a, b, c in ids:
        up[top(b)] = top(a)
        up[top(c)] = top(a)
    return np.array([top(x) for x in ids[:, 0]])


class Model:
    def __init__(self, v, n, m):
        self.v, self.n, self.m = v.reshape(-1, 3, 3), n.reshape(-1, 3, 3), m.reshape(-1, 3)[:, 0]
        many = len(self.v)
        self.part = parts(v)
        self.hinge, self.axis, self.moves = np.zeros((many, 3)), np.zeros((many, 3)), np.zeros((many, 4))

    def hang(self, which, hinge, axis, moves):
        assert which.any(), "nothing there"
        self.hinge[which] = hinge
        self.axis[which] = axis / np.linalg.norm(axis)
        self.moves[which] = moves

    def whole(self, x, z, along, moves, axis=RIGHT, y=None):
        """Parts that begin and end about there turn as a whole. `along` is where the hinge is, from
        the front to the back."""
        found = np.zeros(len(self.v), bool)
        for part in np.unique(self.part):
            these = self.part == part
            q = self.v[these].reshape(-1, 3)
            lo, hi = q.min(0), q.max(0)
            if abs(lo[0] - x[0]) + abs(hi[0] - x[1]) < 0.15 and abs(lo[2] - z[0]) + abs(hi[2] - z[1]) < 0.15:
                found |= these
        q = self.v[found].reshape(-1, 3)
        lo, hi = q.min(0), q.max(0)
        at = np.array([(lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2 if y is None else y, lo[2] + along * (hi[2] - lo[2])])
        self.hang(found, at, np.asarray(axis, float), moves)

    def cut(self, walls, box):
        """Split all triangles along walls (point and direction inwards) and say which are inside."""
        middle = self.v.mean(1)
        still = ~self.moves.any(1)
        lo, hi = self.v.min(1), self.v.max(1)
        near = still & (hi >= box[0]).all(1) & (lo <= box[1]).all(1)
        kept = {k: [getattr(self, k)[~near]] for k in ("v", "n", "m", "part", "hinge", "axis", "moves")}
        inside = [np.zeros((~near).sum(), bool)]
        for i in np.flatnonzero(near):
            todo, away = np.concatenate([self.v[i], self.n[i]], 1), []
            for at, way in walls:
                here, there = split(todo, at, way)
                if len(there) > 2:
                    away.append(there)
                todo = here
                if len(todo) < 3:
                    break
            for poly, is_in in [(a, False) for a in away] + ([(todo, True)] if len(todo) > 2 else []):
                for k in range(1, len(poly) - 1):
                    t = poly[[0, k, k + 1]]
                    if np.linalg.norm(np.cross(t[1, :3] - t[0, :3], t[2, :3] - t[0, :3])) < 1e-6:
                        continue
                    kept["v"].append(t[None, :, :3])
                    kept["n"].append(t[None, :, 3:])
                    for k2 in ("m", "part", "hinge", "axis", "moves"):
                        kept[k2].append(getattr(self, k2)[i:i + 1])
                    inside.append(np.array([is_in]))
        for k, all_ in kept.items():
            setattr(self, k, np.concatenate(all_))
        return np.concatenate(inside)

    def flap(self, x, z, moves, low=-1.2, high=0.6):
        """Behind a line on both wings, from `x[0], z[0]` to `x[1], z[1]`. `moves` are for the right one."""
        for side in (1, -1):
            a, b = np.array([side * x[0], 0, z[0]]), np.array([side * x[1], 0, z[1]])
            along = (b - a) * side
            back = np.array([-along[2], 0, along[0]])
            walls = [(a, back), (a, RIGHT * side), (b, -RIGHT * side)]
            box = (np.array([min(a[0], b[0]), low, min(z)]), np.array([max(a[0], b[0]), high, 20]))
            these = self.cut(walls, box)
            q = self.v[these].reshape(-1, 3)
            # In the middle of the wing's thickness right at the hinge.
            near = q[np.abs((q - a) @ back) < 0.02 * np.linalg.norm(back)]
            a[1] = b[1] = 0
            for end, at in ((a, x[0]), (b, x[1])):
                close = near[np.argsort(np.abs(np.abs(near[:, 0]) - at))[:4]]
                end[1] = (close[:, 1].min() + close[:, 1].max()) / 2
            roll = moves[1] * side
            self.hang(these, a, (b - a) * side, [moves[0], roll, moves[2], moves[3]])

    def rudder(self, y, z, x, moves):
        """Behind a line on the fins, from the lower to the upper end. No `x` for a single fin."""
        for side in (1, -1) if x else (0,):
            x0, x1 = (side * x[0], side * x[1]) if x else (0, 0)
            a, b = np.array([x0, y[0], z[0]]), np.array([x1, y[1], z[1]])
            back = np.array([0, -(z[1] - z[0]), y[1] - y[0]])
            walls = [(a, back), (a, UP), (b, -UP)]
            box = (np.array([min(x0, x1) - 0.3, y[0], min(z)]), np.array([max(x0, x1) + 0.3, y[1], 20]))
            these = self.cut(walls, box)
            self.hang(these, a, b - a, [0, 0, moves[2], moves[3] * side])


def split(poly, at, way):
    """The part of a polygon in front of a wall, and the one behind it."""
    if len(poly) == 0:
        return poly, poly
    far = (poly[:, :3] - at) @ way
    here, there = [], []
    for i in range(len(poly)):
        j = (i + 1) % len(poly)
        (here if far[i] >= 0 else there).append(poly[i])
        if (far[i] >= 0) != (far[j] >= 0):
            middle = poly[i] + (poly[j] - poly[i]) * (far[i] / (far[i] - far[j]))
            here.append(middle)
            there.append(middle)
    return np.array(here), np.array(there)


# Turning around the right wing's direction, less than nothing lifts the rear edge.
AILERON = [0, -24, 0, 16]
FLAP = [0, 0, 0, 30]
ELEVON = [-18, -15, 0, 0]
RUDDER = [0, 0, 26, 0]
# Two rudders also spread to brake.
RUDDERS = [0, 0, 24, 22]


def pair(model, x, z, along, moves):
    """A part on each side. `moves` are for the right one."""
    model.whole(x, z, along, moves)
    model.whole((-x[1], -x[0]), z, along, [moves[0], -moves[1], moves[2], moves[3]])


def hinges(name, model):
    tail, canard = [-22, -9, 0, 0], [20, 0, 0, -30]
    if name == "f15":
        pair(model, (1.72, 4.39), (5.95, 9.80), 0.5, tail)
        model.flap((4.0, 5.9), (4.55, 5.05), AILERON)
        model.flap((2.2, 3.95), (4.2, 4.54), FLAP)
        model.rudder((0.95, 2.6), (7.55, 8.0), (1.78, 1.78), RUDDERS)
    elif name == "f14":
        pair(model, (2.16, 5.22), (5.10, 9.72), 0.55, [-22, -14, 0, 0])
        model.rudder((1.0, 2.9), (8.55, 9.45), (1.49, 1.635), [0, 0, 24, 0])
        for side in (1, -1):
            x = sorted((side * 1.98, side * 10.17))
            model.whole(x, (0.25, 4.53), 0.4, [0, 0, 0, -46 * side], axis=UP)
            moved = model.moves[:, 3] == -46 * side
            model.hinge[moved] = [side * SWEEP_AT[0], 0.42, SWEEP_AT[1]]
    elif name == "typhoon":
        for x in ((0.31, 1.92), (0.30, 1.91)):
            pair(model, x, (-5.78, -3.54), 0.55, canard)
        model.flap((1.45, 3.2), (4.45, 4.5), ELEVON)
        model.flap((3.25, 5.1), (4.5, 4.58), ELEVON)
        model.rudder((1.4, 3.2), (6.0, 7.05), None, RUDDER)
    elif name == "rafale":
        pair(model, (1.19, 2.65), (-2.32, -0.52), 0.55, canard)
        model.flap((2.0, 3.5), (4.65, 4.7), ELEVON)
        model.flap((3.55, 5.05), (4.7, 4.76), ELEVON)
        model.rudder((1.1, 2.5), (5.95, 6.85), None, RUDDER)
    elif name == "f4":
        model.whole((-2.49, 2.49), (5.74, 8.95), 0.6, [-20, 0, 0, 0])
        model.flap((2.4, 3.9), (2.95, 3.4), AILERON)
        model.rudder((1.3, 2.7), (8.1, 8.5), None, RUDDER)
    elif name == "mig29":
        pair(model, (1.69, 3.83), (4.50, 8.06), 0.55, tail)
        model.flap((3.9, 5.45), (3.65, 4.05), AILERON)
        model.flap((2.2, 3.85), (3.2, 3.63), FLAP)
        model.rudder((0.95, 2.4), (5.85, 6.18), (1.66, 1.84), RUDDERS)
    elif name == "mig21":
        model.whole((0.43, 1.86), (3.34, 6.65), 0.55, tail)
        model.whole((-1.82, -0.38), (3.34, 6.65), 0.55, [tail[0], -tail[1], 0, 0])
        model.flap((2.15, 3.3), (1.9, 2.05), AILERON)
        model.flap((0.8, 2.1), (1.65, 1.89), FLAP)
        model.rudder((1.0, 1.85), (5.35, 6.2), None, RUDDER)
    elif name == "j20":
        pair(model, (1.69, 3.90), (-3.92, -0.87), 0.55, canard)
        model.flap((4.45, 6.2), (7.0, 6.95), AILERON)
        model.flap((2.65, 4.4), (6.95, 7.0), FLAP)
        # Its fins turn as a whole.
        model.whole((1.90, 3.24), (6.42, 10.20), 0.6, [0, 0, 15, 14], axis=(1.25, 2.2, 0))
        model.whole((-3.24, -1.90), (6.42, 10.20), 0.6, [0, 0, 15, -14], axis=(-1.25, 2.2, 0))


# Where the wings of the F-14 turn: to the right and back. The game knows it too.
SWEEP_AT = (2.9, 2.2)
