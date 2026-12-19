"""The real shaders of bench.py: where each comes from, its inputs, how its versions are compiled and compared.

Each entry: name, group (lighting, post, compute), what it does, `up` (project, licence, upstream files at a commit),
`entry` (the Fledge entry point), stage, kind (render: a full-screen draw; compute), `original` and maybe `hlsl`
(lang, file, entry, defines, include), sizes, res(size) -> {logical name: (kind, data)}, `alias` per column (MSL
parameter name -> logical name; the Fledge names are the logical ones), out (the logical output), tol, frac.
"""
import os
import struct

import numpy as np

import scene

HERE = os.path.dirname(os.path.abspath(__file__))
PORTS = os.path.join(HERE, "ports")
ORIG = os.path.join(HERE, "orig")
UP = os.path.join(HERE, "upstream")
SCREENS = [("1080p", (1920, 1080)), ("4K", (3840, 2160))]

SASCHA = ("Sascha Willems, Vulkan C++ examples", "MIT", "https://github.com/SaschaWillems/Vulkan", "4415c09b08f3042d12c018944cc6641e1cca07d3")
KHRONOS = ("Khronos glTF Sample Renderer", "Apache-2.0", "https://github.com/KhronosGroup/glTF-Sample-Renderer", "82d229b66428194190e5d8d99c406c4651cdd4c5")
FILAMENT = ("Google Filament", "Apache-2.0", "https://github.com/google/filament", "30c80ec479abd3e693c33a5ea095ccc7b0b44ee4")
CAS = ("AMD FidelityFX CAS", "MIT", "https://github.com/GPUOpen-Effects/FidelityFX-CAS", "9fabcc9a2c45f958aff55ddfda337e74ef894b7f")
FSR = ("AMD FidelityFX FSR 1", "MIT", "https://github.com/GPUOpen-Effects/FidelityFX-FSR", "a21ffb8f6c13233ba336352bdff293894c706575")
BEVY = ("Bevy", "MIT or Apache-2.0", "https://github.com/bevyengine/bevy", "137b7782eeabdac1939706a4ef2dc7af3ed5f939")
PREFIX = ("Thomas Smith, GPUPrefixSums", "MIT", "https://github.com/b0nes164/GPUPrefixSums", "98d93a4e9ed2f3c8353119515bf9be90a2e137ad")


def f32(*v):
    return struct.pack(f"<{len(v)}f", *v)


def i32(*v):
    return struct.pack(f"<{len(v)}i", *v)


def u32(*v):
    return struct.pack(f"<{len(v)}I", *v)


def mat(m):
    """A 4 x 4 numpy matrix as GLSL stores it, column by column."""
    return np.asarray(m, np.float32).T.tobytes()


SHADERS = []


def shader(**kw):
    SHADERS.append(kw)


# ---------------------------------------------------------------------------------------------------------- lighting

LIGHTS = [((-2.5, 2.2, 1.5), (1.0, 0.85, 0.7), 6.0), ((2.6, 1.6, 0.8), (0.6, 0.7, 1.0), 5.0), ((0.0, 3.5, -2.5), (1.0, 1.0, 1.0), 8.0),
          ((-1.0, 0.6, 3.0), (1.0, 0.5, 0.3), 3.0), ((1.5, 0.4, -0.5), (0.4, 1.0, 0.5), 3.0), ((0.0, 4.0, 3.5), (0.9, 0.9, 1.0), 7.0)]


def deferred_res(size):
    g = scene.render(*size)
    lights = b"".join(f32(*p, 1.0) + f32(*c) + f32(r) for p, c, r in LIGHTS)
    view = f32(*scene.EYE, 1.0) + i32(0, 0, 0, 0)
    return {
        "position": ("tex", g["position"]), "normals": ("tex", g["normal"]), "albedos": ("tex", g["albedo"]), "smp": ("smp", "nearest"),
        "lights": ("buf", lights), "view": ("buf", view), "ubo": ("buf", lights + view + bytes(12)),
    }


shader(
    name="deferred", group="lighting", what="deferred lighting of a G-buffer by 6 point lights (Phong)",
    up=[SASCHA + (["shaders/glsl/deferred/deferred.frag", "shaders/hlsl/deferred/deferred.frag"],)],
    entry="deferred", stage="frag", kind="render", sizes=SCREENS, target=lambda s: s, res=deferred_res,
    original={"lang": "glsl", "file": f"{UP}/sascha-deferred/deferred.frag.glsl"},
    hlsl={"lang": "hlsl", "file": f"{UP}/sascha-deferred/deferred.frag.hlsl", "entry": "main"},
    alias={"original": {"samplerposition": "position", "samplerpositionSmplr": "smp", "samplerNormal": "normals", "samplerNormalSmplr": "smp",
                        "samplerAlbedo": "albedos", "samplerAlbedoSmplr": "smp"},
           "hlsl": {"textureposition": "position", "samplerposition": "smp", "textureNormal": "normals", "samplerNormal": "smp",
                    "textureAlbedo": "albedos", "samplerAlbedo": "smp", "buffer:4": "ubo"}},
    out="target0", tol=1e-3, frac=0.001,
)


def ssao_res(size):
    g = scene.render(*size)
    rng = np.random.default_rng(1)
    kernel = []
    for i in range(64):
        v = np.array([rng.random() * 2 - 1, rng.random() * 2 - 1, rng.random()])
        v = v / np.linalg.norm(v) * rng.random()
        sc = i / 64
        v *= 0.1 + 0.9 * sc * sc
        kernel += [*v, 0.0]
    noise = rng.random((4, 4, 4)).astype(np.float32)
    proj = mat(scene.projection(*size))
    return {"positions": ("tex", g["viewpos"]), "normals": ("tex", g["viewnormal"]), "noise": ("tex", noise), "smp": ("smp", "nearest"),
            "repeat": ("smp", "nearest:repeat"), "samples": ("buf", f32(*kernel)), "camera": ("buf", proj)}


shader(
    name="ssao", group="lighting", what="screen-space ambient occlusion, 64 samples per pixel",
    up=[SASCHA + (["shaders/glsl/ssao/ssao.frag", "shaders/hlsl/ssao/ssao.frag"],)],
    entry="ssao", stage="frag", kind="render", sizes=SCREENS, target=lambda s: s, res=ssao_res,
    # the upstream HLSL version has no bias against banding: another result, so no column
    original={"lang": "glsl", "file": f"{UP}/sascha-ssao/ssao.frag.glsl"},
    alias={"original": {"samplerPositionDepth": "positions", "samplerPositionDepthSmplr": "smp", "samplerNormal": "normals", "samplerNormalSmplr": "smp",
                        "ssaoNoise": "noise", "ssaoNoiseSmplr": "repeat", "uboSSAOKernel": "samples", "ubo": "camera"},
           "hlsl": {"texturePositionDepth": "positions", "samplerPositionDepth": "smp", "textureNormal": "normals", "samplerNormal": "smp",
                    "ssaoNoiseTexture": "noise", "ssaoNoiseSampler": "repeat", "buffer:3": "samples", "buffer:4": "camera"}},
    out="target0", r32=True, tol=1e-3, frac=0.002,
)


def shadow_res(size):
    g = scene.render(*size)
    sm = scene.shadow_map(2048).copy()
    # the depth bias of the shadow pass of the sample
    sm[..., 0] += 0.002
    ls = scene.light_space()
    light = mat(ls) + f32(*(scene.LIGHT_DIR * 10), 1.0) + f32(*scene.EYE, 1.0)
    return {"light": ("buf", light), "shadow_map": ("tex", sm), "positions": ("tex", g["position"]), "normals": ("tex", g["normal"]),
            "albedos": ("tex", g["albedo"]), "smp": ("smp", "linear"), "near": ("smp", "nearest")}


shader(
    name="shadow", group="lighting", what="shadow map lookup with 3 x 3 percentage-closer filtering, diffuse light",
    up=[SASCHA + (["shaders/glsl/shadowmapping/scene.frag", "shaders/glsl/shadowmapping/scene.vert"],)],
    entry="shadow", stage="frag", kind="render", sizes=SCREENS, target=lambda s: s, res=shadow_res,
    # scene.frag with the per-vertex inputs of scene.vert read from a G-buffer (orig/shadow.frag)
    original={"lang": "glsl", "file": f"{ORIG}/shadow.frag"},
    alias={"original": {"shadowMap": "shadow_map", "shadowMapSmplr": "smp", "samplerPosition": "positions", "samplerPositionSmplr": "near",
                        "samplerNormal": "normals", "samplerNormalSmplr": "near", "samplerAlbedo": "albedos", "samplerAlbedoSmplr": "near",
                        "ubo": "light"}},
    out="target0", tol=1e-3, frac=0.002,
)


def gltf_res(size):
    g = scene.render(*size)
    spec, diff = scene.environment(128, 8)
    d = scene.LIGHT_DIR

    def light(direction, rng, color, intensity, pos, inner, outer, kind):
        return f32(*direction, rng) + f32(*color, intensity) + f32(*pos, inner) + f32(outer) + i32(kind, 0, 0)

    lights = b"".join([
        light(-d, 0.0, (1.0, 0.95, 0.85), 2.5, (0, 0, 0), 0.0, 0.0, 0),
        light((0, -1, 0), 8.0, (1.0, 0.6, 0.3), 12.0, (-2.0, 2.5, 1.0), 0.0, 0.0, 1),
        light((0.2, -1.0, -0.3), 0.0, (0.5, 0.7, 1.0), 30.0, (1.5, 3.5, 1.5), 0.95, 0.8, 2),
        light((0, -1, 0), 6.0, (0.6, 1.0, 0.6), 6.0, (2.5, 1.0, -1.0), 0.0, 0.0, 1),
    ])
    params = f32(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0) + f32(*scene.EYE, 1.0) + f32(0.5, 0.5, 0.5) + i32(0) + f32(0, 0, 0) + i32(8)
    return {"lights": ("buf", lights + bytes(64)), "p": ("buf", params), "lambertian": ("cube", (32, 1, diff)), "ggx": ("cube", (128, 8, spec)),
            "lut": ("tex", scene.brdf_lut(128)), "positions": ("tex", g["position"]), "normals": ("tex", g["normal"]),
            "base_colors": ("tex", g["albedo"]), "metal_rough": ("tex", g["material"]), "smp": ("smp", "linear")}


shader(
    name="gltf_pbr", group="lighting", what="glTF metallic-roughness PBR: image-based light (2 cubes, a lookup table) and 4 punctual lights",
    up=[KHRONOS + (["source/Renderer/shaders/pbr.frag", "brdf.glsl", "ibl.glsl", "punctual.glsl", "functions.glsl"],)],
    entry="gltf_pbr", stage="frag", kind="render", sizes=SCREENS, target=lambda s: s, res=gltf_res,
    # the branches of pbr.frag for this material, with the functions it calls, in one file (orig/gltf_pbr.frag)
    original={"lang": "glsl", "file": f"{ORIG}/gltf_pbr.frag"},
    alias={"original": {"Lights": "lights", "_Params": "p", "u_LambertianEnvSampler": "lambertian", "u_GGXEnvSampler": "ggx", "u_GGXLUT": "lut",
                        "u_Position": "positions", "u_Normal": "normals", "u_BaseColor": "base_colors", "u_MetallicRoughness": "metal_rough",
                        **{f"{t}Smplr": "smp" for t in ["u_LambertianEnvSampler", "u_GGXEnvSampler", "u_GGXLUT", "u_Position", "u_Normal",
                                                        "u_BaseColor", "u_MetallicRoughness"]}, "buffer:0": "lights", "buffer:1": "p"}},
    out="target0", tol=2e-3, frac=0.002,
)


# ------------------------------------------------------------------------------------------------------ post-processing

def groups(n, k):
    return (n + k - 1) // k


def cas_res(size):
    w, h = size
    sharp = -1.0 / (8.0 + (5.0 - 8.0) * 0.5)
    c = u32(*struct.unpack("<4I", f32(1.0, 1.0, 0.0, 0.0))) + f32(sharp) + u32(0, *struct.unpack("<I", f32(8.0)), 0)
    return {"c": ("buf", c), "src": ("tex", scene.render(w, h)["ldr"]), "dst": ("img", (w, h))}


shader(
    name="cas", group="post", what="AMD FidelityFX CAS, contrast adaptive sharpening (sharpen only, fp32), compute",
    up=[CAS + (["ffx-cas/ffx_cas.h", "ffx-cas/ffx_a.h", "sample/src/VK/CAS_Shader.glsl", "sample/src/DX12/CAS_Shader.hlsl"],)],
    entry="cas", stage="comp", kind="compute", tg=(64, 1, 1), sizes=SCREENS, res=cas_res,
    grid=lambda s: (groups(s[0], 16) * 64, groups(s[1], 16), 1),
    original={"lang": "glsl", "file": f"{UP}/fidelityfx-cas/CAS_Shader.glsl", "include": [f"{UP}/fidelityfx-cas"],
              "defines": ["CAS_SAMPLE_SHARPEN_ONLY=1", "CAS_SAMPLE_FP16=0"]},
    hlsl={"lang": "hlsl", "file": f"{UP}/fidelityfx-cas/CAS_Shader.hlsl", "entry": "mainCS", "include": [f"{UP}/fidelityfx-cas"],
          "defines": ["CAS_SAMPLE_SHARPEN_ONLY=1", "CAS_SAMPLE_FP16=0", "WIDTH=64", "HEIGHT=1", "DEPTH=1"]},
    alias={"original": {"imgSrc": "src", "imgDst": "dst", "buffer:0": "c"}, "hlsl": {"InputTexture": "src", "OutputTexture": "dst", "buffer:0": "c"}},
    out="dst", lanes=[0, 1, 2], tol=1e-4, frac=0.001,
)


def fbits(*v):
    return list(struct.unpack(f"<{len(v)}I", f32(*v)))


def easu_res(size):
    w, h = size
    iw, ih = w * 2 // 3, h * 2 // 3
    con0 = fbits(iw / w, ih / h, 0.5 * iw / w - 0.5, 0.5 * ih / h - 0.5)
    con1 = fbits(1 / iw, 1 / ih, 1 / iw, -1 / ih)
    con2 = fbits(-1 / iw, 2 / ih, 1 / iw, 2 / ih)
    con3 = fbits(0 / iw, 4 / ih) + [0, 0]
    c = u32(*con0, *con1, *con2, *con3, 0, 0, 0, 0)
    return {"c": ("buf", c), "src": ("tex", scene.render(iw, ih)["ldr"]), "dst": ("img", (w, h)), "smp": ("smp", "linear")}


FSR_UP = FSR + (["ffx-fsr/ffx_fsr1.h", "ffx-fsr/ffx_a.h", "sample/src/VK/FSR_Pass.glsl", "sample/src/VK/FSR_Pass.hlsl"],)
FSR_ALIAS = {"original": {"InputTexture": "src", "OutputTexture": "dst", "InputSampler": "smp", "buffer:0": "c"},
             "hlsl": {"InputTexture": "src", "OutputTexture": "dst", "samLinearClamp": "smp", "buffer:0": "c"}}


def fsr(name, what, res, defines):
    shader(
        name=name, group="post", what=what, up=[FSR_UP], entry=name, stage="comp", kind="compute", tg=(64, 1, 1), sizes=SCREENS, res=res,
        grid=lambda s: (groups(s[0], 16) * 64, groups(s[1], 16), 1),
        original={"lang": "glsl", "file": f"{UP}/fidelityfx-fsr1/FSR_Pass.glsl", "include": [f"{UP}/fidelityfx-fsr1"],
                  "defines": ["SAMPLE_SLOW_FALLBACK=1", "SAMPLE_BILINEAR=0"] + defines},
        # the HLSL version: glslang does not parse its ffx_a.h (line 1089, f32tof16 under A_HLSL_6_2); it needs dxc
        alias=FSR_ALIAS, out="dst", lanes=[0, 1, 2], tol=1e-4, frac=0.001,
    )


fsr("easu", "AMD FidelityFX FSR 1 EASU, edge-adaptive upsampling by 1.5 (fp32), compute", easu_res, ["SAMPLE_EASU=1", "SAMPLE_RCAS=0"])


def rcas_res(size):
    w, h = size
    c = u32(*fbits(2 ** -0.2), 0, 0, 0) + bytes(64)
    # the GLSL version declares the sampler of the sample, which RCAS does not use
    return {"c": ("buf", c), "src": ("tex", scene.render(w, h)["ldr"]), "dst": ("img", (w, h)), "smp": ("smp", "nearest")}


fsr("rcas", "AMD FidelityFX FSR 1 RCAS, robust contrast adaptive sharpening (fp32), compute", rcas_res, ["SAMPLE_EASU=0", "SAMPLE_RCAS=1"])


def bloom_uniforms(w, h):
    threshold, softness = 1.0, 0.5
    knee = threshold * softness
    return f32(threshold, threshold - knee, 2.0 * knee, 0.25 / (knee + 0.00001), 0, 0, 1, 1, 1, 1, w / h, 0)


BLOOM_ALIAS = {"original": {"texture:0": "input", "sampler:1": "s", "buffer:2": "u"}}


shader(
    name="bloom_down", group="post", what="Bevy bloom, first downsample: 13 taps, Karis average, soft threshold (half size)",
    up=[BEVY + (["crates/bevy_post_process/src/bloom/bloom.wesl"],)],
    entry="bloom_down", stage="frag", kind="render", sizes=SCREENS, target=lambda s: (s[0] // 2, s[1] // 2),
    res=lambda s: {"input": ("tex", scene.render(*s)["hdr"]), "s": ("smp", "linear"), "u": ("buf", bloom_uniforms(*s))},
    original={"lang": "wgsl", "file": f"{ORIG}/bloom.wgsl", "entry": "downsample_first"},
    alias=BLOOM_ALIAS, out="target0", tol=1e-3, frac=0.001,
)

shader(
    name="bloom_up", group="post", what="Bevy bloom, upsample: 3 x 3 tent filter (to double size)",
    up=[BEVY + (["crates/bevy_post_process/src/bloom/bloom.wesl"],)],
    entry="bloom_up", stage="frag", kind="render", sizes=SCREENS, target=lambda s: s,
    res=lambda s: {"input": ("tex", scene.render(s[0] // 2, s[1] // 2)["hdr"]), "s": ("smp", "linear"), "u": ("buf", bloom_uniforms(*s))},
    original={"lang": "wgsl", "file": f"{ORIG}/bloom.wgsl", "entry": "upsample"},
    alias=BLOOM_ALIAS, out="target0", tol=1e-3, frac=0.001,
)


def tonemap_res(size):
    g = f32(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0)
    for v in [(1.1, 1.0, 0.9), (1.05, 1.0, 1.1), (1.0, 1.1, 0.95), (1.0, 1.0, 1.05), (0.01, 0.0, -0.01)]:
        g += f32(*v, 0)
    g += f32(0.2, 0.7, 0.3, 0.0, 1.1, 0, 0, 0)
    return {"g": ("buf", g), "hdr": ("tex", scene.render(*size)["hdr"]), "s": ("smp", "linear")}


shader(
    name="tonemap", group="post", what="Bevy tone mapping: sectional color grading, fitted ACES, deband dither",
    up=[BEVY + (["crates/bevy_core_pipeline/src/tonemapping/tonemapping.wesl", "tonemapping_frag.wesl"],)],
    entry="tonemap", stage="frag", kind="render", sizes=SCREENS, target=lambda s: s, res=tonemap_res,
    original={"lang": "wgsl", "file": f"{ORIG}/tonemapping.wgsl", "entry": "fragment"},
    alias={"original": {"buffer:0": "g", "texture:1": "hdr", "sampler:2": "s"}}, out="target0", tol=1e-3, frac=0.001,
)


def taa_res(size):
    cur = scene.render(*size, jitter=(0.25, -0.25))
    prev = scene.render(*size, jitter=(-0.25, 0.25))["hdr"].copy()
    # the history is tone mapped, with the confidence in alpha
    prev[..., :3] /= prev[..., :3].max(-1, keepdims=True) + 1.0
    prev[..., 3] = 8.0
    return {"view_target": ("tex", cur["hdr"]), "history": ("tex", prev), "motion_vectors": ("tex", cur["motion"]), "depth": ("tex", cur["depth"]),
            "nearest": ("smp", "nearest"), "linear": ("smp", "linear")}


shader(
    name="taa", group="post", what="Bevy temporal anti-aliasing: reprojection, Catmull-Rom history, variance clipping (2 targets)",
    up=[BEVY + (["crates/bevy_anti_alias/src/taa/taa.wesl"],)],
    entry="taa", stage="frag", kind="render", sizes=SCREENS, target=lambda s: s, targets=2, res=taa_res,
    original={"lang": "wgsl", "file": f"{ORIG}/taa.wgsl", "entry": "taa"},
    alias={"original": {"texture:0": "view_target", "texture:1": "history", "texture:2": "motion_vectors", "texture:3": "depth",
                        "sampler:4": "nearest", "sampler:5": "linear"}},
    # the last step divides by 1 - the brightest channel, which makes rounding a thousand times larger at 30 and
    # more: compared as color / (1 + brightest), the space the shader works in
    out="target0", tonemapped=True, tol=1e-3, frac=0.001,
)


# ------------------------------------------------------------------------------------------------------------- compute

def nbody_res(n):
    rng = np.random.default_rng(3)
    # 6 attractors with particles around them, as in the sample
    centers = np.array([[5, 0, 0], [-5, 0, 0], [0, 0, 5], [0, 0, -5], [0, 4, 0], [0, -8, 0]], np.float32) * 1.5
    c = centers[np.arange(n) % 6]
    pos = c + rng.normal(size=(n, 3)).astype(np.float32) * 0.75
    mass = np.where(np.arange(n) < 6, 90000.0, rng.uniform(0.25, 1.0, n) * 75.0).astype(np.float32)
    vel = np.cross(pos - c, [0, 1, 0]).astype(np.float32) * 0.1
    parts = np.concatenate([pos, mass[:, None], vel, (np.arange(n) % 6 / 6.0)[:, None].astype(np.float32)], 1).astype(np.float32)
    params = f32(0.002) + i32(n) + f32(0.002, 0.75, 0.05, 0, 0, 0)
    return {"particles": ("buf", parts.tobytes()), "p": ("buf", params)}


shader(
    name="nbody", test=2048, group="compute", what="N-body gravity with a shared-memory tile per workgroup of 256",
    up=[SASCHA + (["shaders/glsl/computenbody/particle_calculate.comp", "shaders/hlsl/computenbody/particle_calculate.comp"],)],
    entry="nbody", stage="comp", kind="compute", tg=(256, 1, 1), sizes=[("16K", 16384), ("64K", 65536)], res=nbody_res,
    grid=lambda n: (n, 1, 1),
    original={"lang": "glsl", "file": f"{UP}/sascha-computenbody/particle_calculate.comp.glsl"},
    hlsl={"lang": "hlsl", "file": f"{UP}/sascha-computenbody/particle_calculate.comp.hlsl", "entry": "main"},
    alias={"original": {"buffer:0": "particles", "buffer:1": "p"}, "hlsl": {"particles_1": "particles", "buffer:1": "p"}},
    out="particles", tol=1e-3, frac=0.001,
)


def cloth_res(n):
    rng = np.random.default_rng(5)
    size = 5.0
    gx, gz = np.meshgrid(np.linspace(-size / 2, size / 2, n), np.linspace(-size / 2, size / 2, n))
    pos = np.stack([gx, -2.0 + 0.3 * np.sin(gx * 2) * np.cos(gz * 2) + rng.normal(size=gx.shape) * 0.002, gz, np.ones_like(gx)], -1)
    vel = np.concatenate([rng.normal(size=gx.shape + (3,)) * 0.05, np.zeros(gx.shape + (1,))], -1)
    uv = np.stack([gx / size + 0.5, gz / size + 0.5, np.zeros_like(gx), np.zeros_like(gx)], -1)
    parts = np.concatenate([pos, vel, uv, np.zeros(gx.shape + (4,))], -1).astype(np.float32).reshape(-1, 16)
    d = size / (n - 1)
    params = f32(0.000333, 0.1, 2000.0, 0.25, d, d, d * 2 ** 0.5, 1.0, 0, 0, 0, 0, 0, 9.8, 0, 0) + i32(n, n, 0, 0)
    return {"particle_in": ("buf", parts.tobytes()), "particle_out": ("buf", parts.tobytes()), "p": ("buf", params), "push": ("buf", u32(1, 0, 0, 0))}


shader(
    name="cloth", test=30, group="compute", what="cloth: springs to 8 neighbours, integration, sphere collision, normals",
    up=[SASCHA + (["shaders/glsl/computecloth/cloth.comp", "shaders/hlsl/computecloth/cloth.comp"],)],
    entry="cloth", stage="comp", kind="compute", tg=(10, 10, 1), sizes=[("200x200", 200), ("1000x1000", 1000)], res=cloth_res,
    grid=lambda n: (n, n, 1),
    original={"lang": "glsl", "file": f"{UP}/sascha-computecloth/cloth.comp.glsl"},
    # no HLSL column: through glslang and SPIRV-Cross its two buffers alias one binding and its push constant is lost
    alias={"original": {"buffer:0": "particle_in", "buffer:1": "particle_out", "buffer:2": "p", "pushConsts": "push"}},
    out="particle_out", tol=1e-3, frac=0.001,
)


def scan_res(n):
    rng = np.random.default_rng(7)
    x = rng.integers(0, 16, n, dtype=np.uint32)
    vec_size = n // 4
    blocks = (vec_size + 1023) // 1024
    # the inclusive sums of the blocks, as the reduce and spine passes leave them
    red = np.cumsum(x.reshape(blocks, -1).sum(1, dtype=np.uint64)).astype(np.uint32)
    return {"info": ("buf", u32(n, vec_size, blocks, 0)), "scan_in": ("buf", x.tobytes()), "scan_out": ("buf", bytes(4 * n)),
            "reduction": ("buf", red.tobytes())}


shader(
    name="scan", test=1 << 16, group="compute", what="prefix sum, the downsweep of reduce-then-scan: subgroup scans and a shared-memory spine",
    up=[PREFIX + (["GPUPrefixSumsWebGPUapis/SharedShaders/rts.wgsl"],)],
    entry="scan", stage="comp", kind="compute", tg=(256, 1, 1), sizes=[("4M", 1 << 22), ("16M", 1 << 24)], res=scan_res,
    grid=lambda n: ((n // 4 + 1023) // 1024 * 256, 1, 1),
    original={"lang": "wgsl", "file": f"{UP}/gpuprefixsums/rts.wgsl", "entry": "downsweep"},
    alias={"original": {"buffer:0": "info", "buffer:1": "scan_in", "buffer:2": "scan_out", "buffer:4": "reduction"}},
    out="scan_out", as_="u32", tol=0, frac=0,
)
