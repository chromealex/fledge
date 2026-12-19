"""How many AIVERSE shader blocks use only features that Fledge shaders have. A covered block is not a ported one.

Usage: python3 tools/coverage.py REPO REV FLEDGE [-v]
  REPO: an AIVERSE checkout (only read, with git), REV: a revision such as origin/main,
  FLEDGE: the fledge binary. Run it from the root of the Fledge repository (it reads tests/shaders).
A feature counts as there when a Fledge sample that uses it compiles for Metal (PROOF). Three groups:
- FEATURES: the list of shader.py, the first survey;
- MORE: what that list does not name and a Fledge shader cannot write;
- REWRITE: what Fledge has no name for but a shader can write in another way. These do not count as missing.
All are regular expressions on the text of a block, comments removed, so the numbers are estimates: a macro can
hide a use, and `automatic mip level` also counts samples of textures that have one level.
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
MORE = [
    ('array field in a uniform block', None),
    ('array field in a storage struct', None),
    ('automatic mip level', r'\btexture\s*\(\s*(?!\d)\w+\s*,|\.sample\s*\((?:(?!level|gradient2d|bias)[^;])*;'),
    ('sample with gradients or bias', r'textureGrad|gradient2d\s*\(|\bbias\s*\('),
    ('depth written by a fragment', r'gl_FragDepth|\[\[\s*depth'),
    ('table of textures', r'aiverseTextureTable|AiverseTextureTable|nonuniformEXT|array<\s*texture'),
    ('pointers in buffers', r'buffer_reference|struct\s+\w+\s*\{[^}]*\b(?:device|constant)\s+(?:const\s+)?\w+\s*\*[^}]*\}'),
    ('draws encoded on the GPU (Metal)', r'render_command|command_buffer'),
]
REWRITE = [
    ('isnan, isinf, isfinite', r'\bisnan\b|\bisinf\b|\bisfinite\b'),
    ('any, all, lane-wise comparisons', r'(?<![\w.])(?:any|all|lessThan|greaterThan|lessThanEqual|greaterThanEqual|notEqual)\s*\('),
    ('table of constants in a function', r'\w+\s+\w+\s*\[\s*\d*\s*\]\s*=\s*[\w{]'),
    ('parameters that are written (inout, thread T&)', r'\binout\b|\bthread\s+\w+\s*&'),
    ('8-bit items', r'\buchar4?\b'),
    ('packed norms, half pairs, carries', r'npackUnorm|npack_unorm|packHalf2x16|uaddCarry|usubBorrow|imulExtended'),
    ('push constants (a uniform buffer in Fledge)', r'push_constant'),
    ('switch', r'\bswitch\s*\('),
]


def array_fields(texts):
    """Names of the structs of a file that hold an array, also in a struct inside them; and their bodies."""
    bodies = {m[1]: re.sub(r'\[\[.*?\]\]', '', m[2]) for t in texts for m in re.finditer(r'\bstruct\s+(\w+)\s*\{(.*?)\}\s*;', t, re.S)}
    hold = {n for n, b in bodies.items() if re.search(r'\w\s+\w+\s*\[[^\]]+\]', b)}
    while True:
        more = {n for n, b in bodies.items() if n not in hold and any(re.search(r'\b%s\s+\w+\s*;' % h, b) for h in hold)}
        if not more:
            return hold
        hold |= more


def arrays_in(b, kind, hold):
    """(in a uniform block, as its only field; in a uniform block with other fields; in a storage struct)"""
    only = mixed = storage = False
    if kind == 'glsl':
        for m in re.finditer(r'\b(uniform|buffer)\s+\w+\s*\{([^}]*)\}', b):
            body = m[2]
            arr = bool(re.search(r'\w\s+\w+\s*\[[^\]]+\]', body))
            nested = any(re.search(r'\b%s\s+\w+\s*(?:\[[^\]]*\])?\s*;' % h, body) for h in hold)
            if m[1] == 'uniform':
                only |= arr and body.count(';') == 1 and not nested
                mixed |= nested or arr and body.count(';') > 1
            else:
                storage |= nested or body.count(';') > 1 and '[' in body
    else:
        for h in hold:
            if re.search(r'\bconstant\s+%s\b' % h, b):
                mixed = True
            if re.search(r'\bdevice\s+(?:const\s+)?%s\b|\bconst\s+device\s+%s\b' % (h, h), b):
                storage = True
    return only, mixed, storage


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
    'table of textures': ['tables', 'tablefrag'],
    'instancing': ['instanced'],
    'indirect args': ['indirect'],
    'array field in a uniform block': ['uniforms', 'fixed'],
    'array field in a storage struct': ['fixed'],
    'automatic mip level': ['mips'],
    'sample with gradients or bias': ['mips'],
    'depth written by a fragment': ['fragdepth'],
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
old = 0
forms = collections.Counter()
rewrites = collections.Counter()
blocks = collections.defaultdict(list)
for path, sha in items:
    p.stdin.write((sha + '\n').encode())
    p.stdin.flush()
    h = p.stdout.readline().split()
    d = p.stdout.read(int(h[2]))
    p.stdout.read(1)
    t = d.decode('utf-8', 'replace')
    hold = array_fields([re.sub(r'//[^\n]*|/\*.*?\*/', ' ', m.group(2), flags=re.S) for m in rs.finditer(t)])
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
        old += not lack
        b = re.sub(r'//[^\n]*|/\*.*?\*/', ' ', b, flags=re.S)
        only, mixed, storage = arrays_in(b, kind, hold)
        forms[f'{kind}: an array alone in a uniform block'] += only
        forms[f'{kind}: an array with other fields in a uniform block'] += mixed
        uses = {'array field in a uniform block': only or mixed, 'array field in a storage struct': storage}
        lack += [f for f, r in MORE if (uses[f] if r is None else re.search(r, b)) and not ok.get(f, False)]
        for f, r in REWRITE:
            rewrites[f] += bool(re.search(r, b))
        if lack:
            for f in lack:
                missing[f] += 1
                blocks[f].append(f'{path} ({kind}, line {t[:m.start()].count(chr(10)) + 1})')
        else:
            covered += 1
print(f'covered {covered}/{total}')
print(f'by the features of shader.py alone {old}/{total}')
for f, n in missing.most_common():
    print(f'missing {f}: {n} blocks')
    if verbose:
        for b in blocks[f]:
            print('   ', b)
for f, n in sorted(forms.items()):
    print(f'form {f}: {n} blocks')
for f, n in rewrites.most_common():
    print(f'to rewrite {f}: {n} blocks')
