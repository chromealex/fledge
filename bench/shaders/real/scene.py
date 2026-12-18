"""Inputs of the real-shader benchmarks: a small room with spheres, ray cast in numpy (no downloads).

render(w, h) gives the G-buffer of the view (world position, normal, albedo, material, view-space position and
depth, motion vectors), a shadow map from the light, and lit HDR and LDR colors. Everything is float32 RGBA,
row by row from the top, as metalrun's textures take them.
"""
import functools

import numpy as np

EYE = np.array([0.4, 1.7, 6.0], np.float32)
AT = np.array([0.0, 1.0, 0.0], np.float32)
FOV = 60.0
LIGHT_DIR = np.array([0.45, 0.8, 0.4], np.float32)
LIGHT_DIR /= np.linalg.norm(LIGHT_DIR)
# planes: normal, offset (n.p = d), albedo, roughness, metallic, emissive
PLANES = [
    ((0, 1, 0), 0.0, "checker", 0.55, 0.0),
    ((0, 0, 1), -4.0, (0.75, 0.7, 0.62), 0.9, 0.0),
    ((1, 0, 0), -4.0, (0.7, 0.18, 0.15), 0.8, 0.0),
    ((-1, 0, 0), -4.0, (0.18, 0.55, 0.2), 0.8, 0.0),
]
# spheres: center, radius, albedo, roughness, metallic, emissive strength
SPHERES = [
    ((-1.8, 0.9, -1.0), 0.9, (0.95, 0.64, 0.54), 0.25, 1.0, 0.0),
    ((0.2, 0.6, 0.2), 0.6, (0.9, 0.9, 0.92), 0.05, 1.0, 0.0),
    ((1.9, 1.1, -1.6), 1.1, (0.2, 0.35, 0.8), 0.45, 0.0, 0.0),
    ((-0.6, 0.35, 1.6), 0.35, (0.95, 0.85, 0.3), 0.7, 0.0, 0.0),
    ((1.3, 0.3, 1.4), 0.3, (1.0, 0.6, 0.2), 0.3, 0.0, 30.0),
    ((-2.6, 2.6, -3.2), 0.25, (0.6, 0.8, 1.0), 0.3, 0.0, 60.0),
    ((0.9, 2.3, -0.4), 0.45, (0.3, 0.9, 0.5), 0.15, 0.5, 0.0),
]


def look_at(eye, at, up=(0, 1, 0)):
    f = at - eye
    f = f / np.linalg.norm(f)
    s = np.cross(f, up)
    s = s / np.linalg.norm(s)
    u = np.cross(s, f)
    return s, u, f


def view_matrix():
    """World to view (right-handed, looking down -z), column-major as GLSL takes it."""
    s, u, f = look_at(EYE, AT)
    m = np.identity(4, np.float32)
    m[0, :3], m[1, :3], m[2, :3] = s, u, -f
    m[:3, 3] = -m[:3, :3] @ EYE
    return m


def projection(w, h, near=0.1, far=50.0):
    """Vulkan clip space (depth 0 to 1, y down), as Sascha Willems' samples set it up."""
    t = 1.0 / np.tan(np.radians(FOV) / 2)
    m = np.zeros((4, 4), np.float32)
    m[0, 0] = t / (w / h)
    m[1, 1] = -t
    m[2, 2] = far / (near - far)
    m[2, 3] = near * far / (near - far)
    m[3, 2] = -1
    return m


def cast(origin, dirs, walls=True):
    """Nearest hit of rays: t, normal, object index. Without walls: the floor and the spheres only (the light
    shines over the walls)."""
    n = dirs.shape[0]
    t = np.full(n, np.inf, np.float32)
    nrm = np.zeros((n, 3), np.float32)
    obj = np.full(n, -1, np.int32)
    o = np.broadcast_to(origin, dirs.shape) if origin.ndim == 1 else origin
    for i, (pn, d, *_rest) in enumerate(PLANES if walls else PLANES[:1]):
        pn = np.array(pn, np.float32)
        den = dirs @ pn
        with np.errstate(divide="ignore", invalid="ignore"):
            ti = (d - o @ pn) / den
        hit = (den < -1e-6) & (ti > 1e-4) & (ti < t)
        t[hit], obj[hit] = ti[hit], i
        nrm[hit] = pn
    for j, (c, r, *_rest) in enumerate(SPHERES):
        oc = o - np.array(c, np.float32)
        b = np.einsum("ij,ij->i", oc, dirs)
        cc = np.einsum("ij,ij->i", oc, oc) - r * r
        disc = b * b - cc
        ok = disc > 0
        ti = np.where(ok, -b - np.sqrt(np.where(ok, disc, 0)), np.inf)
        hit = ok & (ti > 1e-4) & (ti < t)
        t[hit], obj[hit] = ti[hit], len(PLANES) + j
        p = o[hit] + dirs[hit] * ti[hit, None]
        nrm[hit] = (p - np.array(c, np.float32)) / r
    return t, nrm, obj


def materials(pos, obj):
    n = pos.shape[0]
    alb = np.zeros((n, 3), np.float32)
    rough = np.zeros(n, np.float32)
    metal = np.zeros(n, np.float32)
    emit = np.zeros(n, np.float32)
    for i, (_n, _d, a, r, m) in enumerate(PLANES):
        k = obj == i
        if a == "checker":
            c = ((np.floor(pos[k, 0] * 1.5) + np.floor(pos[k, 2] * 1.5)) % 2).astype(np.float32)
            alb[k] = np.stack([0.25 + 0.55 * c, 0.24 + 0.5 * c, 0.22 + 0.45 * c], 1)
        else:
            alb[k] = a
        rough[k], metal[k] = r, m
    for j, (_c, _r, a, r, m, e) in enumerate(SPHERES):
        k = obj == len(PLANES) + j
        alb[k], rough[k], metal[k], emit[k] = a, r, m, e
    return alb, rough, metal, emit


def rgba(*chans):
    return np.ascontiguousarray(np.stack([np.broadcast_to(c, chans[0].shape) for c in chans], -1).astype(np.float32))


@functools.lru_cache(maxsize=2)
def render(w, h, jitter=(0.0, 0.0)):
    s, u, f = look_at(EYE, AT)
    t = np.tan(np.radians(FOV) / 2)
    ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
    px = ((xs + 0.5 + jitter[0]) / w * 2 - 1) * t * w / h
    py = (1 - (ys + 0.5 + jitter[1]) / h * 2) * t
    dirs = px[..., None] * s + py[..., None] * u + f
    dirs = (dirs / np.linalg.norm(dirs, axis=-1, keepdims=True)).reshape(-1, 3).astype(np.float32)
    tt, nrm, obj = cast(EYE, dirs)
    pos = EYE + dirs * tt[:, None]
    alb, rough, metal, emit = materials(pos, obj)
    # shadows from the directional light
    st, _, _ = cast(pos + nrm * 1e-3, np.broadcast_to(LIGHT_DIR, pos.shape).astype(np.float32), walls=False)
    lit = (st == np.inf).astype(np.float32)
    ndl = np.clip(nrm @ LIGHT_DIR, 0, None)
    hv = LIGHT_DIR - dirs
    hv /= np.linalg.norm(hv, axis=-1, keepdims=True)
    spec = np.clip(np.einsum("ij,ij->i", nrm, hv), 0, None) ** (2.0 / np.maximum(rough, 0.03) ** 2) * (1 - 0.5 * rough)
    hdr = alb * (0.12 + 2.6 * ndl * lit)[:, None] + (spec * lit * 3.0)[:, None] * np.where(metal[:, None] > 0.5, alb, 0.6) + (emit[:, None] * alb)
    V = view_matrix()
    vpos = pos @ V[:3, :3].T + V[:3, 3]
    vnrm = nrm @ V[:3, :3].T
    # motion: the camera moved a little since the last frame, and so did each sphere
    mv = np.zeros((pos.shape[0], 2), np.float32)
    mv[:, 0] = 0.6 / w + (obj >= len(PLANES)) * 1.5 / w
    mv[:, 1] = -0.3 / h
    shape = (h, w)
    g = lambda a: a.reshape(shape + a.shape[1:])
    pos, nrm, alb, vpos, vnrm, hdr, mv = map(g, (pos, nrm, alb, vpos, vnrm, hdr, mv))
    rough, metal, tt, lit = map(g, (rough, metal, tt, lit))
    # depth as the hardware stores it (0 near, 1 far, Vulkan), and reversed-z as Bevy does
    near, far = 0.1, 50.0
    zv = -vpos[..., 2]
    ndc = far * (zv - near) / (zv * (far - near))
    ldr = hdr / (1 + hdr.max(-1, keepdims=True))
    return {
        "position": rgba(pos[..., 0], pos[..., 1], pos[..., 2], zv),
        "normal": rgba(nrm[..., 0], nrm[..., 1], nrm[..., 2], np.zeros(shape, np.float32)),
        "albedo": rgba(alb[..., 0], alb[..., 1], alb[..., 2], 1 - rough),
        "material": rgba(rough, metal, np.ones(shape, np.float32), np.ones(shape, np.float32)),
        # Sascha Willems' SSAO G-buffer: view-space position with linear depth, normal as 0..1
        "viewpos": rgba(vpos[..., 0], vpos[..., 1], vpos[..., 2], zv),
        "viewnormal": rgba(vnrm[..., 0] * 0.5 + 0.5, vnrm[..., 1] * 0.5 + 0.5, vnrm[..., 2] * 0.5 + 0.5, np.ones(shape, np.float32)),
        "hdr": rgba(hdr[..., 0], hdr[..., 1], hdr[..., 2], np.ones(shape, np.float32)),
        "ldr": rgba(ldr[..., 0], ldr[..., 1], ldr[..., 2], np.ones(shape, np.float32)),
        "motion": rgba(mv[..., 0], mv[..., 1], np.zeros(shape, np.float32), np.zeros(shape, np.float32)),
        "depth": rgba(1 - ndc, np.zeros(shape, np.float32), np.zeros(shape, np.float32), np.zeros(shape, np.float32)),
    }


def light_space():
    """Orthographic view of the light over the room, with Vulkan's depth 0 to 1, column-major."""
    s, u, f = look_at(LIGHT_DIR * 10, np.zeros(3, np.float32), (0, 0, -1) if abs(LIGHT_DIR[1]) > 0.99 else (0, 1, 0))
    v = np.identity(4, np.float32)
    v[0, :3], v[1, :3], v[2, :3] = s, u, -f
    v[:3, 3] = -v[:3, :3] @ (LIGHT_DIR * 10)
    half, near, far = 7.0, 1.0, 25.0
    p = np.identity(4, np.float32)
    p[0, 0] = p[1, 1] = 1 / half
    p[2, 2] = -1 / (far - near)
    p[2, 3] = -near / (far - near)
    return p @ v


@functools.lru_cache(maxsize=1)
def shadow_map(n=2048):
    """Depth of the nearest surface for the light, as the shadow pass of Sascha Willems' sample stores it."""
    m = light_space()
    inv = np.linalg.inv(m)
    ys, xs = np.mgrid[0:n, 0:n].astype(np.float32)
    # texel (x, y) holds the light-space point with st = (x, y) / n; st = ndc * 0.5 + 0.5
    nx = (xs + 0.5) / n * 2 - 1
    ny = (ys + 0.5) / n * 2 - 1
    pts = np.stack([nx, ny, np.zeros_like(nx), np.ones_like(nx)], -1).reshape(-1, 4) @ inv.T
    origins = (pts[:, :3] / pts[:, 3:]).astype(np.float32)
    d = (inv @ np.array([0, 0, 1, 0], np.float32))[:3]
    d = (d / np.linalg.norm(d)).astype(np.float32)
    t, _, _ = cast(origins, np.broadcast_to(d, origins.shape).astype(np.float32), walls=False)
    hit = origins + d * np.where(np.isinf(t), 100.0, t)[:, None]
    z = (np.concatenate([hit, np.ones((hit.shape[0], 1), np.float32)], 1) @ m.T)[:, 2]
    z = np.clip(z, 0, 1).reshape(n, n).astype(np.float32)
    return rgba(z, z, z, np.ones_like(z))


def environment(size=128, levels=8):
    """A sky and ground cube for image-based lighting, with box-filtered mips (the faces +x, -x, +y, -y, +z, -z),
    and its diffuse (Lambertian) version of 32 pixels."""

    def face_dirs(n, face):
        c = (np.arange(n, dtype=np.float32) + 0.5) / n * 2 - 1
        tc, sc = np.meshgrid(c, c, indexing="ij")
        one = np.ones_like(sc)
        d = [np.stack([one, -tc, -sc], -1), np.stack([-one, -tc, sc], -1), np.stack([sc, one, tc], -1),
             np.stack([sc, -one, -tc], -1), np.stack([sc, -tc, one], -1), np.stack([-sc, -tc, -one], -1)][face]
        return d / np.linalg.norm(d, axis=-1, keepdims=True)

    def sky(d):
        up = np.clip(d[..., 1], -1, 1)
        sun = np.clip(d @ LIGHT_DIR, 0, 1) ** 400 * 80
        sky_c = np.array([0.35, 0.55, 0.95]) * (0.4 + 0.8 * np.clip(up, 0, 1))[..., None] + np.array([1.0, 0.9, 0.8]) * sun[..., None]
        ground = np.array([0.3, 0.26, 0.22]) * (0.3 + 0.2 * np.clip(-up, 0, 1))[..., None]
        return np.where(up[..., None] > 0, sky_c, ground)

    lvl = [np.stack([sky(face_dirs(size, f)) for f in range(6)])]
    for _ in range(1, levels):
        a = lvl[-1]
        lvl.append(0.25 * (a[:, ::2, ::2] + a[:, 1::2, ::2] + a[:, ::2, 1::2] + a[:, 1::2, 1::2]))
    spec = np.concatenate([rgba(l[..., 0], l[..., 1], l[..., 2], np.ones(l.shape[:3])).reshape(-1) for l in lvl])
    # diffuse: the average of the sky over a cosine lobe, by a few directions
    n = 32
    diff = []
    for f in range(6):
        d = face_dirs(n, f)
        acc = np.zeros(d.shape, np.float64)
        rng = np.random.default_rng(f)
        smp = rng.normal(size=(64, 3))
        smp /= np.linalg.norm(smp, axis=1, keepdims=True)
        for s in smp:
            w = np.clip(d @ s, 0, None)
            acc += w[..., None] * sky(np.broadcast_to(s, d.shape))
        acc /= 64 / 4
        diff.append(rgba(acc[..., 0], acc[..., 1], acc[..., 2], np.ones(d.shape[:2])))
    return spec.astype(np.float32), np.concatenate([x.reshape(-1) for x in diff]).astype(np.float32)


def brdf_lut(n=128):
    """The split-sum GGX lookup table (scale, bias) by n.v and roughness, from Karis' analytic fit."""
    nv, r = np.meshgrid((np.arange(n) + 0.5) / n, (np.arange(n) + 0.5) / n)
    c0 = np.array([-1, -0.0275, -0.572, 0.022])
    c1 = np.array([1, 0.0425, 1.04, -0.04])
    rr = r[..., None] * c0 + c1
    a004 = np.minimum(rr[..., 0] * rr[..., 0], np.exp2(-9.28 * nv)) * rr[..., 0] + rr[..., 1]
    ab_x = a004 * -1.04 + rr[..., 2]
    ab_y = a004 * 1.04 + rr[..., 3]
    return rgba(ab_x.astype(np.float32), ab_y.astype(np.float32), np.zeros_like(nv, np.float32), np.ones_like(nv, np.float32))
