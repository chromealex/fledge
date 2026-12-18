import subprocess, sys, re, os, collections
repo=sys.argv[1]; rev=sys.argv[2]
ls=subprocess.run(['git','-C',repo,'ls-tree','-r',rev],capture_output=True,text=True).stdout.splitlines()
EXT={'.cpp','.cc','.h','.hpp','.inl','.c','.mm','.m','.inc'}
def sub(p):
    a=p.split('/')
    if a[0]=='engine':
        d=a[1]; f=a[-1]
        if d=='render':
            if re.search(r'(Gi|LumaWeave|Lumen|Radiance|Probe|Surfel|Irradiance|Ddgi|Restir|Ssgi|Voxel)',f): return 'render: GI'
            if re.search(r'(Shader|Shaders)\.h$',f): return 'render: shader text'
            return 'render: passes/frame'
        if d in('gfx','compute'): return 'gfx RHI (Metal/Vulkan/GL/D3D/WebGPU)'
        if d=='spatial': return 'spatial/GPU queries'
        m={'game':'game core/ECS','core':'game core/ECS','sim':'game core/ECS','scene':'game core/ECS','data':'game core/ECS','actor':'game core/ECS','gameplay':'game core/ECS','mechanics':'mechanics/AI/meta','bots':'mechanics/AI/meta','meta':'mechanics/AI/meta','strategy':'mechanics/AI/meta','buildings':'mechanics/AI/meta','nav':'navigation',
           'physics':'physics/destruction/cloth/fluid','destruction':'physics/destruction/cloth/fluid','cloth':'physics/destruction/cloth/fluid','fluid':'physics/destruction/cloth/fluid','vehicles':'physics/destruction/cloth/fluid','cables':'physics/destruction/cloth/fluid',
           'animation':'animation/View/Spine','view':'animation/View/Spine','spine':'animation/View/Spine','character':'digital humans (VIVID)',
           'world':'world/terrain/water/weather/roads','roads':'world/terrain/water/weather/roads','physis':'world/terrain/water/weather/roads','voxel':'world/terrain/water/weather/roads',
           'fx':'VFX (SpectraFX)','net':'networking/services','grpc':'networking/services','services':'networking/services','collab':'networking/services','pulse':'networking/services',
           'audio':'audio/voice/video','voice':'audio/voice/video','video':'audio/voice/video',
           'assets':'assets/packaging/bake','pack':'assets/packaging/bake','bake':'assets/packaging/bake','atlas':'assets/packaging/bake','geometry':'assets/packaging/bake',
           'platform':'platform layer','xr':'platform layer','splash':'platform layer',
           'ui':'runtime UI/markup/i18n','markup':'runtime UI/markup/i18n','i18n':'runtime UI/markup/i18n',
           'livepatch':'scripting/mods/livepatch','mods':'scripting/mods/livepatch','agent_bridge':'scripting/mods/livepatch','playtest':'scripting/mods/livepatch',
           'toolkit':'toolkit (archon/voxel)','neural':'neural','experiments':'experiments'}
        return m.get(d,'engine other')
    if a[0]=='apps':
        if a[1] in('editor','studio-native'): return 'editor/Studio (+MCP ops)'
        if a[1]=='renderbench': return 'tools (C++)'
        return 'apps: client/server/viewers'
    if a[0]=='libraries': return 'mechanics libraries'
    if a[0]=='platform': return 'platform layer'
    if a[0] in('tools','sdk','plugins','games','examples','demos'): return 'tools (C++)'
    if a[0]=='tests': return 'tests'
    if a[0]=='third_party': return 'THIRD_PARTY'
    return 'other'
R={
 'template':r'\btemplate\s*<',
 'metaprog':r'if constexpr|enable_if|\brequires\b|\bconcept\b|std::is_\w+|decltype|std::variant|std::visit|std::tuple|std::index_sequence',
 'virtual':r'\bvirtual\b',
 'inherit':r'\b(?:class|struct)\s+\w+\s*(?:final\s*)?:\s*(?:public|private|protected)?\s*[\w:]+',
 'dtor':r'~\w+\s*\(\s*\)',
 'smartptr':r'unique_ptr|shared_ptr|make_unique|make_shared',
 'opover':r'\boperator\s*(?:[-+*/%^&|~!=<>]=?|\[\]|\(\)|==|<<|>>)',
 'simd':r'_mm_\w+|_mm256|__m128|float32x4_t|vld1q|vaddq|<arm_neon|<immintrin|simd_float\d|simd::|wasm_simd|v128_t',
 'union':r'\bunion\b',
 'bitcast':r'std::bit_cast|reinterpret_cast|memcpy\s*\(',
 'placement/alloc':r'\bnew\s*\(\s*[\w&]|std::pmr|aligned_alloc|alignas|posix_memalign|Allocator\b|Arena\b',
 'atomic':r'std::atomic|memory_order',
 'threads':r'std::thread|std::mutex|condition_variable|std::async|std::jthread|dispatch_async|std::lock_guard|std::scoped_lock',
 'coroutine':r'\bco_await\b|\bco_yield\b|\bco_return\b',
 'exception':r'\btry\s*\{|\bthrow\b|catch\s*\(',
 'constexpr':r'\bconstexpr\b',
 'macro':r'^\s*#\s*define\b',
 'lambda':r'\[[&=\w, *]*\]\s*(?:\([^()]*\))?\s*(?:mutable\s*)?(?:->\s*[\w:<>]+\s*)?\{',
 'std::function':r'std::function',
 'objc':r'@interface|@implementation|\[\w+\s+\w+[:\]]|\bid<MTL',
 'jni':r'JNIEnv|JNIEXPORT|jobject',
 'rawstr':r'R"\w*\(',
 'fixedpoint':r'\bFixed\w*\b|\bfx32\b|\bFix64\b|\bFp32\b',
}
CR={k:re.compile(v,re.M) for k,v in R.items()}
items=[]
for l in ls:
    meta,path=l.split('\t',1); mode,typ,sha=meta.split()
    if typ=='blob' and os.path.splitext(path)[1] in EXT: items.append((path,sha))
p=subprocess.Popen(['git','-C',repo,'cat-file','--batch'],stdin=subprocess.PIPE,stdout=subprocess.PIPE)
S=collections.defaultdict(lambda: collections.Counter())
for path,sha in items:
    p.stdin.write((sha+'\n').encode()); p.stdin.flush()
    hdr=p.stdout.readline().split(); size=int(hdr[2]); data=p.stdout.read(size); p.stdout.read(1)
    s=sub(path); t=data.decode('utf-8','replace')
    c=S[s]; c['files']+=1; c['lines']+=t.count('\n')
    if path.endswith('.mm') or path.endswith('.m'): c['objc_lines']+=t.count('\n')
    if s=='THIRD_PARTY': continue
    for k,r in CR.items(): c[k]+=len(r.findall(t))
cols=['files','lines','objc_lines']+list(R)
print('subsystem\t'+'\t'.join(cols))
for s in sorted(S,key=lambda s:-S[s]['lines']):
    print(s+'\t'+'\t'.join(str(S[s][k]) for k in cols))
