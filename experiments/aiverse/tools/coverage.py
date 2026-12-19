"""How many AIVERSE shader blocks Fledge can write: a block counts when every feature it uses (the regexes of
shader.py) has a Fledge shader test that compiles for Metal.

Usage: python3 tools/coverage.py REPO REV FLEDGE [-v]
  REPO: an AIVERSE checkout (only read, with git), REV: a revision such as origin/main,
  FLEDGE: the fledge binary. Run it from the root of the Fledge repository (it reads tests/shaders).
A covered block is not a ported block: it only uses features that Fledge has a compiling sample for.
Prints `covered N/TOTAL`, then each missing feature with its number of blocks; -v also lists the blocks.
"""
import collections, os, re, subprocess, sys

repo, rev, fledge = sys.argv[1:4]
verbose = "-v" in sys.argv[4:]

# the regexes of shader.py, in its order
FEATURES = [
    ('compute', r'kernel void|local_size_x|gl_GlobalInvocationID'),
    ('atomics', r'atomic_fetch|atomicAdd|atomicMin|atomicMax|atomic_uint|atomicExchange|atomicCompSwap'),
    ('threadgroup/shared', r'threadgroup\s+\w|\bshared\s+\w'),
    ('barrier', r'threadgroup_barrier|\bbarrier\(\)|memoryBarrier'),
    ('subgroup/simd', r'simd_\w+\(|subgroup\w*\('),
    ('ray query', r'rayQuery|intersector<|ray_query|acceleration_structure|accelerationStructure'),
    ('mesh', r'\[\[mesh\]\]|\[\[object\]\]|mesh_grid'),
    ('shadow sampler', r'sampler2DShadow|depth2d|sample_compare|texture2DShadow'),
    ('texture arrays/cube', r'sampler2DArray|texture2d_array|samplerCube|texturecube|sampler3D|texture3d'),
    ('image store/write', r'imageStore|\.write\('),
    ('half/mediump', r'\bhalf[234]?\b|mediump|lowp'),
    ('MRT/color attachments', r'\[\[color\([1-9]\)\]\]|layout\s*\(\s*location\s*=\s*[1-9]\s*\)\s*out'),
    ('framebuffer fetch/imageblock', r'imageblock|\[\[color\(0\)\]\][^;]*,|gl_LastFragData|subpassLoad|framebufferFetch'),
    ('64-bit int', r'\blong\b|\bulong\b|I64|uint64|int64'),
    ('discard', r'discard_fragment|\bdiscard\b'),
    ('derivatives', r'dfdx|dFdx|fwidth|dfdy'),
    ('instancing', r'instance_id|gl_InstanceID|gl_InstanceIndex'),
    ('indirect args', r'MTLDraw\w*IndirectArguments|DrawIndexedIndirect|indirect'),
]
# the Fledge tests that show each feature; a feature without one is missing
PROOF = {
    'compute': ['mandel'],
    'atomics': ['atomics'],
    'threadgroup/shared': ['workgroup'],
    'barrier': ['workgroup', 'atomics'],
    'subgroup/simd': ['workgroup'],
    'ray query': ['rayquery'],
    'mesh': ['mesh'],
    'shadow sampler': ['shadow', 'shadowfrag'],
    'texture arrays/cube': ['layers', 'cube'],
    'image store/write': ['formats', 'blur'],
    'half/mediump': ['half'],
    'MRT/color attachments': ['instanced'],
    '64-bit int': ['wide'],
    'discard': ['fragment'],
    'derivatives': ['fragment'],
    'instancing': ['instanced'],
    'indirect args': ['indirect'],
}

ok = {}
for f, tests in PROOF.items():
    good = True
    for t in tests:
        src = os.path.join('tests', 'shaders', t + '.fdg')
        r = subprocess.run([fledge, 'shader', src, '--target', 'msl', '-o', os.devnull], capture_output=True) if os.path.exists(src) else None
        good = good and r is not None and r.returncode == 0
    ok[f] = good

ls = subprocess.run(['git', '-C', repo, 'ls-tree', '-r', rev, '--', 'engine', 'apps', 'libraries'], capture_output=True, text=True).stdout.splitlines()
items = [(l.split('\t', 1)[1], l.split()[2]) for l in ls if os.path.splitext(l.split('\t', 1)[1])[1] in ('.h', '.cpp', '.mm', '.inc')]
p = subprocess.Popen(['git', '-C', repo, 'cat-file', '--batch'], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
rs = re.compile(r'R"(\w*)\((.*?)\)\1"', re.S)
total, covered = 0, 0
missing = collections.Counter()
blocks = collections.defaultdict(list)
for path, sha in items:
    p.stdin.write((sha + '\n').encode())
    p.stdin.flush()
    h = p.stdout.readline().split()
    d = p.stdout.read(int(h[2]))
    p.stdout.read(1)
    t = d.decode('utf-8', 'replace')
    for m in rs.finditer(t):
        b = m.group(2)
        kind = None
        if re.search(r'metal_stdlib|kernel void|\[\[(buffer|thread_position|stage_in|position)|using namespace metal|float4x4|device (const )?\w+\*', b):
            kind = 'msl'
        elif re.search(r'#version|gl_\w+|layout\s*\(|\buniform\b|\bvarying\b|void main\s*\(|texture\(|imageStore|\bvec[234]\b', b):
            kind = 'glsl'
        if not kind:
            continue
        total += 1
        lack = [f for f, r in FEATURES if re.search(r, b) and not ok.get(f, False)]
        if lack:
            for f in lack:
                missing[f] += 1
                blocks[f].append(f'{path} ({kind}, line {t[:m.start()].count(chr(10)) + 1})')
        else:
            covered += 1
print(f'covered {covered}/{total}')
for f, n in missing.most_common():
    print(f'missing {f}: {n} blocks')
    if verbose:
        for b in blocks[f]:
            print('   ', b)
