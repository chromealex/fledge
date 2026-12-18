import subprocess,sys,re,os,collections
repo,rev=sys.argv[1],sys.argv[2]
ls=subprocess.run(['git','-C',repo,'ls-tree','-r',rev,'--','engine','apps','libraries'],capture_output=True,text=True).stdout.splitlines()
items=[(l.split('\t',1)[1],l.split()[2]) for l in ls if os.path.splitext(l.split('\t',1)[1])[1] in('.h','.cpp','.mm','.inc')]
p=subprocess.Popen(['git','-C',repo,'cat-file','--batch'],stdin=subprocess.PIPE,stdout=subprocess.PIPE)
rs=re.compile(r'R"(\w*)\((.*?)\)\1"',re.S)
tot=collections.Counter(); per=collections.Counter()
for path,sha in items:
    p.stdin.write((sha+'\n').encode());p.stdin.flush()
    h=p.stdout.readline().split();d=p.stdout.read(int(h[2]));p.stdout.read(1)
    t=d.decode('utf-8','replace')
    for m in rs.finditer(t):
        b=m.group(2)
        kind=None
        if re.search(r'metal_stdlib|kernel void|\[\[(buffer|thread_position|stage_in|position)|using namespace metal|float4x4|device (const )?\w+\*',b): kind='msl'
        elif re.search(r'#version|gl_\w+|layout\s*\(|\buniform\b|\bvarying\b|void main\s*\(|texture\(|imageStore|\bvec[234]\b',b): kind='glsl'
        if kind:
            n=b.count('\n')+1; tot[kind]+=n; tot[kind+'_blocks']+=1
            per[path.split('/')[0]+'/'+path.split('/')[1]]+=n
            for f,r in [('compute',r'kernel void|local_size_x|gl_GlobalInvocationID'),('atomics',r'atomic_fetch|atomicAdd|atomicMin|atomicMax|atomic_uint|atomicExchange|atomicCompSwap'),('threadgroup/shared',r'threadgroup\s+\w|\bshared\s+\w'),('barrier',r'threadgroup_barrier|\bbarrier\(\)|memoryBarrier'),('subgroup/simd',r'simd_\w+\(|subgroup\w*\('),('ray query',r'rayQuery|intersector<|ray_query|acceleration_structure|accelerationStructure'),('mesh',r'\[\[mesh\]\]|\[\[object\]\]|mesh_grid'),('shadow sampler',r'sampler2DShadow|depth2d|sample_compare|texture2DShadow'),('texture arrays/cube',r'sampler2DArray|texture2d_array|samplerCube|texturecube|sampler3D|texture3d'),('image store/write',r'imageStore|\.write\('),('half/mediump',r'\bhalf[234]?\b|mediump|lowp'),('MRT/color attachments',r'\[\[color\([1-9]\)\]\]|layout\s*\(\s*location\s*=\s*[1-9]\s*\)\s*out'),('framebuffer fetch/imageblock',r'imageblock|\[\[color\(0\)\]\][^;]*,|gl_LastFragData|subpassLoad|framebufferFetch'),('64-bit int',r'\blong\b|\bulong\b|I64|uint64|int64'),('discard',r'discard_fragment|\bdiscard\b'),('derivatives',r'dfdx|dFdx|fwidth|dfdy'),('instancing',r'instance_id|gl_InstanceID|gl_InstanceIndex'),('indirect args',r'MTLDraw\w*IndirectArguments|DrawIndexedIndirect|indirect')]:
                if re.search(r,b): tot['f:'+f]+=1
print(dict(tot)); print(per.most_common(15))
