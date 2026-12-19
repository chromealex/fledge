"""The proof behind the count of coverage.py: shader blocks of AIVERSE drawn at random, ported to Fledge and validated.

Usage: python3 experiments/aiverse/tools/ports.py FLEDGE PORTS [METALRUN]   (in the root of the Fledge repository)
  PORTS: a folder with the ports: bN.fdg for block N, ownerN.fdg for the rewrite of a block left out by decision.
  METALRUN: tests/shaders/host/metalrun.m, built; with it, compare.py beside PORTS runs originals and ports on Metal.
The ports and compare.py are not in this repository, because AIVERSE is not public.

Blocks are numbered from 0 in the order in which coverage.py finds them at REVISION. The blocks were drawn before anyone
looked at them, none was swapped, and a block that is ported only in part does not count. SHADER_TOOLS may name a
folder with validators (dxc). Exits with 1 if a drawn block has no valid port.
"""
import glob, hashlib, os, random, re, shutil, subprocess, sys, tempfile

REVISION = 'dd994f3cd2'
BLOCKS = 1039
# the blocks that used a missing feature on the day of the draw
NOT_COVERED = {181, 415, 417, 418, 732, 738, 740, 720, 727, 728, 123, 124}
# the first draw: 12 of the covered blocks of an earlier revision, seed 20261219, under their numbers at REVISION
FIRST = [712, 426, 722, 884, 631, 607, 389, 646, 210, 855, 761, 231]
# In 631 and 646 a comment had changed since, so the second draw did not know them: it filled up to 60 with 50 blocks,
# not 48, and had the two in its pool (it did not hit them). Both are ported, so nothing that was drawn is left out.
CHANGED = {631, 646}
SEED = 60
# the original calls a helper that reads an array; only entry points take arrays, so the port has the code in place
IN_PLACE = {110: 'buffers', 172: 'buffers', 943: 'buffers', 614: 'an array of a uniform', 831: 'an array of a uniform', 586: 'a local array'}
OWNER = {720: 'one shared buffer with offsets', 727: 'one shared buffer with offsets (also block 728)',
         123: 'draw arguments written by a shader'}
# Texture tables came after the draw. Chosen, not drawn: the one block of the 7 without the engine's material lookup, and one
# of the six with it. WGSL and GLSL ES have no tables, so fledge refuses those targets (FDG0023). glslang knows no ray
# queries, so the HLSL of 418 is only checked with dxc.
TABLES = {181: 'occlusion test in a table of depth levels', 418: 'nearest hit of a ray, with the alpha test of a material'}
STAGES = {'compute': 'comp', 'vertex': 'vert', 'fragment': 'frag', 'mesh': 'mesh'}

if len(sys.argv) < 3:
    sys.exit(__doc__)
fledge, ports = map(os.path.abspath, sys.argv[1:3])
tmp = tempfile.mkdtemp()
if os.environ.get('SHADER_TOOLS'):
    os.environ['PATH'] = os.environ['SHADER_TOOLS'] + os.pathsep + os.environ['PATH']
os.environ['PATH'] += os.pathsep + os.path.expanduser('~/.cargo/bin')


def call(*a):
    r = subprocess.run(a, capture_output=True, text=True)
    return r.returncode == 0, (r.stdout + r.stderr).strip()


def there(tool):
    return call('xcrun', '-f', 'metal')[0] if tool == 'metal' else shutil.which(tool) is not None


TOOLS = {'msl': ['metal'], 'spirv': ['spirv-val'], 'wgsl': ['naga'], 'hlsl': ['dxc', 'glslangValidator'], 'glsl': ['glslangValidator']}
TOOL = {t: next((x for x in c if there(x)), None) for t, c in TOOLS.items()}


unchecked = set()


def validate(src):
    """what is wrong for each target, {} if nothing"""
    ok, out = call(fledge, 'check', src)
    if not ok:
        return {'check': out}
    bad = {}
    text = open(src).read()
    entries = [(m[2], STAGES[m[1]]) for m in re.finditer(r'^@(compute|vertex|fragment|mesh)\b.*\n(?:@.*\n)*fn (\w+)', text, re.M)]
    for t, ext in (('msl', 'metal'), ('spirv', 'spv'), ('wgsl', 'wgsl'), ('hlsl', 'hlsl')):
        p = os.path.join(tmp, 'x.' + ext)
        ok, out = call(fledge, 'shader', src, '--target', t, '-o', p)
        if ok and TOOL[t] == 'metal':
            ok, out = call('xcrun', 'metal', '-std=metal3.1', '-c', p, '-o', p + '.air')
        elif ok and t != 'hlsl' and TOOL[t]:
            ok, out = call(TOOL[t], p)
        elif ok and TOOL[t]:
            for m in re.finditer(r'^// (\w+): dxc (.*) -E (\S+)', open(p).read(), re.M):
                stage = dict(entries)[m[1]]
                if TOOL[t] == 'dxc':
                    ok, out = call('dxc', *m[2].split(), '-E', m[3], p, '-Fo', p + '.o')
                elif 'RayQuery' in open(p).read():
                    unchecked.add(os.path.basename(src))
                else:
                    # glslang does not know the mark of an index that differs between invocations
                    open(p + '.g', 'w').write(open(p).read().replace('NonUniformResourceIndex', ''))
                    ok, out = call(TOOL[t], '-D', '-V', '-S', stage, '-e', m[3], p + '.g', '-o', p + '.spv')
                if not ok:
                    break
        if not ok:
            bad[t] = out
    for e, stage in entries:
        p = os.path.join(tmp, 'x.' + stage)
        ok, out = call(fledge, 'shader', src, '--target', 'glsl', '--entry', e, '-o', p)
        if ok and TOOL['glsl']:
            ok, out = call(TOOL['glsl'], p)
        if not ok:
            bad['glsl'] = out
    return bad


def repeated(src):
    """(lines of code, lines that repeat a run of four or more lines from further up)"""
    L = [l.strip() for l in open(src) if l.strip() and not l.strip().startswith('//')]
    again = set()
    for i in range(len(L)):
        for j in range(i + 1, len(L)):
            k = 0
            while j + k < len(L) and i + k < j and L[i + k] == L[j + k]:
                k += 1
            if k >= 4:
                again |= set(range(j, j + k))
    return len(L), len(again)


pool = [i for i in range(BLOCKS) if i not in NOT_COVERED and i not in set(FIRST) - CHANGED]
second = sorted(random.Random(SEED).sample(pool, 60 - len(set(FIRST) - CHANGED)))
drawn = FIRST + second
assert len(set(drawn)) == len(drawn)
print(f'AIVERSE {REVISION}: {BLOCKS} blocks, {BLOCKS - len(NOT_COVERED)} covered by text search on the day of the draw')
print(f'drawn: {len(drawn)} ({len(FIRST)} first, {len(second)} with seed {SEED})')
digest = hashlib.sha256()
for p in sorted(glob.glob(os.path.join(ports, '*.fdg'))):
    digest.update(os.path.basename(p).encode() + b'\0' + open(p, 'rb').read() + b'\0')
print(f'SHA-256 over the names and texts of the ports: {digest.hexdigest()}')
print('validators:', ', '.join(f'{t}: {x or "none"}' for t, x in TOOL.items()), '' if TOOL['hlsl'] == 'dxc' else '(HLSL is checked with glslang only: dxc is not installed)')
good = {t: 0 for t in TOOLS}
whole, wrong = [], []
for n in drawn:
    src = os.path.join(ports, f'b{n}.fdg')
    if not os.path.exists(src):
        wrong.append(n)
        print(f'block {n}: no port')
        continue
    bad = validate(src)
    for t in TOOLS:
        good[t] += t not in bad and 'check' not in bad
    for t, out in bad.items():
        print(f'block {n}: {t}: {out[:300]}')
    (wrong if bad else whole).append(n)
print(f'ported and valid on every target: {len(whole)} of {len(drawn)}')
for t in TOOLS:
    print(f'  {t}: {good[t]}' + ('' if TOOL[t] else ' (generated; no validator here)'))
placed = [n for n in IN_PLACE if n in whole]
print(f'ported, with code written in place: {len(placed)} of {len(drawn)}')
for n in placed:
    lines, again = repeated(os.path.join(ports, f'b{n}.fdg'))
    print(f'  block {n} ({IN_PLACE[n]}): {again} of its {lines} lines are copies')
for n, what in OWNER.items():
    src = os.path.join(ports, f'owner{n}.fdg')
    bad = validate(src) if os.path.exists(src) else {'port': 'none'}
    print(f'left out by decision, block {n}: {what}:', 'valid on every target' if not bad else bad)
print('left out by decision, block 124: stays in MSL')
for n, what in TABLES.items():
    src = os.path.join(ports, f'b{n}.fdg')
    bad = validate(src) if os.path.exists(src) else {'port': 'none'}
    refused = [t for t in ('wgsl', 'glsl') if 'FDG0023' in bad.get(t, '')]
    bad = {t: out[:300] for t, out in bad.items() if t not in refused}
    if bad or len(refused) != 2:
        wrong.append(n)
        print(f'table of textures, block {n}: {what}:', bad or 'WGSL or GLSL ES was not refused')
    else:
        print(f'table of textures, block {n}: {what}: valid as MSL and SPIR-V,',
              'HLSL not checked (ray query, no dxc)' if f'b{n}.fdg' in unchecked else 'HLSL', '; no WGSL and GLSL ES (FDG0023)')
if len(sys.argv) > 3:
    p = subprocess.run([sys.executable, os.path.join(os.path.dirname(ports), 'compare.py'), fledge, os.path.abspath(sys.argv[3])], capture_output=True, text=True)
    print('run beside the originals on Metal:')
    print('\n'.join('  ' + l for l in (p.stdout + p.stderr[-1000:]).splitlines()))
    if p.returncode:
        wrong.append('comparison')
shutil.rmtree(tmp)
sys.exit(1 if wrong else 0)
