#!/usr/bin/env python3
"""Draws the `render` samples of tests/shaders with WebGL2 in a headless browser, from the GLSL ES 3.00 of
`fledge shader --target webgl2`, and compares the image with `fledge run NAME.fdg` on the CPU (as gpu.py does
with Metal). WebGL2 has no compute shaders and no storage buffers: samples with those are left out.

Usage: webgl.py FLEDGE BROWSER NAME.fdg WORKDIR
BROWSER: a Chromium (or chrome-headless-shell) that runs WebGL2 on SwiftShader with --headless.
"""
import base64, json, os, re, struct, subprocess, sys

fledge, browser, src, work = sys.argv[1:5]
name = os.path.splitext(os.path.basename(src))[0]
spec = os.path.splitext(src)[0] + ".gpu"
run, res, compares = None, [], []
for line in open(spec):
    w = line.split()
    if not w or w[0].startswith("#"):
        continue
    if w[0] == "render":
        run = [x for x in w if "=" not in x]
        draw = dict(x.split("=") for x in w if "=" in x)
    elif w[0] == "compare":
        compares.append(w[1:])
    else:
        res.append(w)
if not run:
    sys.exit(f"{name}: not a render sample")


def values(words):
    if words[0] == "zeros":
        return [0.0] * int(words[1])
    if words[0] == "py":
        import math
        return list(eval(" ".join(words[1:]), {"math": math}))
    return [float(w.split(":")[-1]) for w in words]


def glsl(entry):
    r = subprocess.run([fledge, "shader", src, "--target", "webgl2", "--entry", entry], capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{name}: fledge shader --target webgl2 --entry {entry}: {r.stdout}{r.stderr}")
    return r.stdout


vs, fs = glsl(run[1]), glsl(run[2])
W, H = int(run[3]), int(run[4])
# resources in parameter order have bindings 0, 1, 2...; the header of the GLSL names them
binds = []
for k, w in enumerate(res):
    if w[0] == "buf":
        fmt = {"i32": "i", "u32": "I", "f32": "f"}[w[2]]
        vs_ = values(w[3:])
        data = struct.pack(f"<{len(vs_)}{fmt}", *[v if fmt == "f" else int(v) for v in vs_])
        binds.append({"kind": "buf", "data": base64.b64encode(data).decode()})
    elif w[0] == "tex":
        vs_ = values(w[4:])
        binds.append({"kind": "tex", "w": int(w[2]), "h": int(w[3]), "data": base64.b64encode(struct.pack(f"<{len(vs_)}f", *vs_)).decode()})
    elif w[0] == "mip":
        vs_ = values(w[5:])
        binds.append({"kind": "mip", "w": int(w[2]), "h": int(w[3]), "levels": int(w[4]), "data": base64.b64encode(struct.pack(f"<{len(vs_)}f", *vs_)).decode()})
    elif w[0] == "depth":
        vs_ = values(w[4:])
        binds.append({"kind": "depth", "w": int(w[2]), "h": int(w[3]), "data": base64.b64encode(struct.pack(f"<{len(vs_)}f", *vs_)).decode()})
    elif w[0] in ("smp", "smpcmp"):
        binds.append({"kind": w[0], "linear": w[1].startswith("linear"), "repeat": w[1].endswith(":repeat")})
    else:
        print(f"SKIP webgl {name}: WebGL2 has no {w[0]}")
        sys.exit(0)
names = {"textures": [], "blocks": []}
for text in (vs, fs):
    for m in re.finditer(r"^// texture binding (\d+) \(\w+\)(?: \+ sampler binding (\d+) \(\w+\))?: (\w+)$", text, re.M):
        names["textures"].append([int(m[1]), int(m[2]) if m[2] else -1, m[3]])
    for m in re.finditer(r"^// buffer binding (\d+) \(\w+\): (\w+)$", text, re.M):
        names["blocks"].append([int(m[1]), m[2]])
job = {"instances": int(draw.get("instances", 1)), "targets": int(draw.get("targets", 1)), "depth": int(draw.get("depth", 0)), "vs": vs, "fs": fs, "w": W, "h": H, "binds": binds, "names": names}
page = os.path.join(work, f"{name}.webgl.html")
open(page, "w").write("""<html><body><pre id=o>not run</pre><script>
const job = JOB;
const out = document.getElementById('o');
function bytes(b) { const s = atob(b); const a = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) a[i] = s.charCodeAt(i); return a; }
try {
  const c = document.createElement('canvas');
  const gl = c.getContext('webgl2');
  if (!gl) throw 'no WebGL2';
  if (!gl.getExtension('EXT_color_buffer_float')) throw 'no EXT_color_buffer_float';
  gl.getExtension('OES_texture_float_linear');
  const sh = (t, s) => { const x = gl.createShader(t); gl.shaderSource(x, s); gl.compileShader(x);
    if (!gl.getShaderParameter(x, gl.COMPILE_STATUS)) throw 'compile: ' + gl.getShaderInfoLog(x); return x; };
  const p = gl.createProgram();
  gl.attachShader(p, sh(gl.VERTEX_SHADER, job.vs));
  gl.attachShader(p, sh(gl.FRAGMENT_SHADER, job.fs));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw 'link: ' + gl.getProgramInfoLog(p);
  gl.useProgram(p);
  job.names.blocks.forEach(([b, n], k) => {
    const i = gl.getUniformBlockIndex(p, n);
    if (i === gl.INVALID_INDEX) return;
    const u = gl.createBuffer();
    gl.bindBuffer(gl.UNIFORM_BUFFER, u);
    gl.bufferData(gl.UNIFORM_BUFFER, bytes(job.binds[b].data), gl.STATIC_DRAW);
    gl.uniformBlockBinding(p, i, k);
    gl.bindBufferBase(gl.UNIFORM_BUFFER, k, u);
  });
  job.names.textures.forEach(([b, s, n], unit) => {
    const r = job.binds[b];
    const t = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, t);
    if (r.kind == 'depth') {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.DEPTH_COMPONENT32F, r.w, r.h, 0, gl.DEPTH_COMPONENT, gl.FLOAT, new Float32Array(bytes(r.data).buffer));
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL);
    } else if (r.kind == 'mip') {
      const d = new Float32Array(bytes(r.data).buffer);
      for (let l = 0, w = r.w, h = r.h, at = 0; l < r.levels; l++) {
        gl.texImage2D(gl.TEXTURE_2D, l, gl.RGBA32F, w, h, 0, gl.RGBA, gl.FLOAT, d.subarray(at, at + w * h * 4));
        at += w * h * 4; w = Math.max(w >> 1, 1); h = Math.max(h >> 1, 1);
      }
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAX_LEVEL, r.levels - 1);
    } else {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, r.w, r.h, 0, gl.RGBA, gl.FLOAT, new Float32Array(bytes(r.data).buffer));
    }
    const sm = s >= 0 ? job.binds[s] : {linear: false, repeat: false};
    const f = sm.linear ? gl.LINEAR : gl.NEAREST, wr = sm.repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE;
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, r.kind != 'mip' ? f : sm.linear ? gl.LINEAR_MIPMAP_LINEAR : gl.NEAREST_MIPMAP_NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, f);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wr);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wr);
    gl.uniform1i(gl.getUniformLocation(p, n), unit);
  });
  const fb = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
  // a unit of its own, so that the textures of the shader stay bound
  gl.activeTexture(gl.TEXTURE0 + 15);
  const at = [];
  for (let k = 0; k < job.targets; k++) {
    const target = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, target);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, job.w, job.h, 0, gl.RGBA, gl.FLOAT, null);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + k, gl.TEXTURE_2D, target, 0);
    at.push(gl.COLOR_ATTACHMENT0 + k);
  }
  gl.drawBuffers(at);
  if (job.depth) {
    const z = gl.createRenderbuffer();
    gl.bindRenderbuffer(gl.RENDERBUFFER, z);
    gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT32F, job.w, job.h);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, z);
    gl.enable(gl.DEPTH_TEST);
    gl.clearDepth(1);
    gl.clear(gl.DEPTH_BUFFER_BIT);
  }
  gl.viewport(0, 0, job.w, job.h);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT);
  gl.drawArraysInstanced(gl.TRIANGLES, 0, 3, job.instances);
  const n = job.w * job.h * 4, px = new Float32Array(n * job.targets);
  at.forEach((a, k) => { gl.readBuffer(a); gl.readPixels(0, 0, job.w, job.h, gl.RGBA, gl.FLOAT, px, n * k); });
  const e = gl.getError();
  if (e) throw 'GL error ' + e;
  out.textContent = 'OK ' + gl.getParameter(gl.RENDERER) + '\\n' + Array.from(px).join(' ');
} catch (e) { out.textContent = 'ERROR ' + e; }
</script></body></html>""".replace("JOB", json.dumps(job)))
r = subprocess.run([browser, "--headless", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--dump-dom", "file://" + os.path.abspath(page)], capture_output=True, text=True, timeout=120)
m = re.search(r'<pre id="o">(.*?)</pre>', r.stdout, re.S)
if not m or not m[1].startswith("OK"):
    sys.exit(f"{name}: WebGL2: {m[1][:2000] if m else r.stdout[-2000:] + r.stderr[-2000:]}")
head, _, nums = m[1].partition("\n")
# with ADJUST_COORDINATE_SPACE (as wgpu's GL backend) row 0 of what GL reads is the top of the image
got = [float(x) for x in nums.split()]
cpu = subprocess.run([fledge, "run", src], capture_output=True, text=True)
if cpu.returncode:
    sys.exit(f"{name}: fledge run: {cpu.stdout}{cpu.stderr}")
want = [float(x) for x in cpu.stdout.split()]
compare = next(c for c in compares if c[0] == "target")
opts = dict(o.split("=") for o in compare[1:])
tol, frac = float(opts.get("tol", 1e-4)), float(opts.get("frac", 0))
if len(got) != len(want):
    sys.exit(f"{name}: WebGL2 gave {len(got)} values, the CPU {len(want)}")
bad = [i for i, (g, c) in enumerate(zip(got, want)) if not abs(g - c) <= tol * max(1.0, abs(c))]
if len(bad) > frac * len(want):
    i = bad[0]
    sys.exit(f"{name}: WebGL2: {len(bad)} of {len(want)} values differ, first at {i} (pixel {i // 4 % W}, {i // 4 // W}): WebGL {got[i]}, CPU {want[i]}")
print(f"{name}: WebGL2 ({head[3:].strip()}) and CPU agree ({len(want)} values, {len(bad)} beyond {tol})")
