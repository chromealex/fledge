#!/usr/bin/env python3
"""Random types of bool, small and large numbers, optionals, enums and structs (nested), each copied by channels,
freeze, spawn, maps, `parallel` and array functions. run, build, build --release and build -g must print what the
interpreter prints. The compiler places the fields and the runtime copies by those places, so a place that is not
the one of C shows here.
Usage: tests/value_layouts.py FLEDGE DIR COUNT [SEED] [asan]   COUNT: programs, or seconds with an s (600s)"""
import random,subprocess,sys,os,time
LIMIT=os.path.join(os.path.dirname(os.path.realpath(__file__)),'lib','limit.pl')
F=os.path.realpath(sys.argv[1]); D=os.path.realpath(sys.argv[2]); count=sys.argv[3]; asan='asan' in sys.argv
seed0=int((sys.argv[4:5] or ['1'])[0])
EXE='.exe' if os.name=='nt' or sys.platform in('msys','cygwin') else '.x'
def more():
    return time.time()-t0<float(count[:-1]) if count.endswith('s') else n<int(count)
os.makedirs(D,exist_ok=True)
env={k:v for k,v in os.environ.items() if k not in('ANTHROPIC_BASE_URL','OPENAI_BASE_URL')}
def val(t,r):
    k=r.randint(1,9)
    return {'bool':f'(i+{k})%{r.randint(2,3)}==0','u8':f'(i*{k}+{k})%251','i16':f'i*{k}-{k*100}','f32':f'f32(i*{k})*0.5','f64':f'f64(i+{k})*0.25','int':f'i*{k}+{k*1000}','long':f'long(i)*{k}','str':f'str(i*{k})'}[t]
def program(r):
    out=[];L=[];types=[]   # (name, showfn)
    prim=['bool','bool','u8','u8','i16','f32','int','f64','long']
    opts=['bool','bool','bool','int','f64','long']
    def sh(t,x):
        if t.endswith('?'): 
            b=t[:-1]
            return f'so_{b}({x})'
        if t in prim or t=='str': return f'str({x})'
        return f'show_{t}({x})'
    out.append('fn so_bool(x: bool?) -> str {\n\tif let v = x { return str(v) }\n\treturn "-"\n}\n'+''.join(f'fn so_{t}(x: {t}?) -> str {{\n\tif let v = x {{ return str(v) }}\n\treturn "-"\n}}\n' for t in('int','f64','long')))
    n=r.randint(4,7)
    names=[]
    for q in range(n):
        def pick(inenum=False):
            c=r.random()
            if names and c<.3: return r.choice(names)
            if c<.55 : return r.choice(opts)+'?' 
            if c<.6 and r.random()<.5: return 'str'
            return r.choice(prim)
        N=f'T{q}'
        if r.random()<.45:
            vs=[[pick(True) for _ in range(r.choice([0,1,1,2,3]))] for _ in range(r.randint(2,4))]
            if not any(vs): vs[0]=['bool']
            out.append(f'enum {N} {{\n'+''.join(f'\tV{q}{k}'+('('+', '.join(v)+')' if v else '')+'\n' for k,v in enumerate(vs))+'}\n')
            m=[];s=[]
            for k,v in enumerate(vs):
                args=[]
                pre=''
                for j,t in enumerate(v): args.append(mk(t,r,names))
                call=f'V{q}{k}'+('('+', '.join(args)+')' if v else '')
                m.append(f'\tif i%{len(vs)}=={k} {{ return {call} }}\n' if k<len(vs)-1 else f'\treturn {call}\n')
                b=', '.join(f'x{j}' for j in range(len(v)))
                s.append(f'\t\tV{q}{k}'+(f'({b})' if v else '')+' => '+(f'"{k}:"+'+'+" "+'.join(sh(t,f'x{j}') for j,t in enumerate(v)) if v else f'"{k}"')+'\n')
            out.append(f'fn mk_{N}(i: int) -> {N} {{\n'+''.join(m)+'}\n')
            out.append(f'fn show_{N}(x: {N}) -> str {{\n\treturn match x {{\n'+''.join(s)+'\t}\n}\n')
        else:
            fs=[pick() for _ in range(r.randint(1,6))]
            out.append(f'struct {N} {{\n'+''.join(f'\tf{j}: {t}\n' for j,t in enumerate(fs))+'}\n')
            out.append(f'fn mk_{N}(i: int) -> {N} {{\n\treturn {N} {{ '+', '.join(f'f{j}: {mk(t,r,names)}' for j,t in enumerate(fs))+' }\n}\n')
            out.append(f'fn show_{N}(x: {N}) -> str {{\n\treturn "("+'+'+" "+'.join(sh(t,f'x.f{j}') for j,t in enumerate(fs))+'+")"\n}\n')
        names.append(N)
    for t in('bool','int','f64','long'):
        out.append(f'fn mo_{t}(i: int) -> {t}? {{\n\tif i%3==0 {{ return none }}\n\treturn {val(t,r)}\n}}\n')
    out.append('fn same[T](x: T) -> T {\n\treturn x\n}\n')
    b=[]
    for q,N in enumerate(names+['bool?']):
        if N=='bool?': mk_,s_='mo_bool','so_bool'
        else: mk_,s_=f'mk_{N}',f'show_{N}'
        b.append(f'''fn go{q}() {{
	let xs: [{N}] = []
	for i in 0..11 {{ push(xs, {mk_}(i)) }}
	var s = ""
	let ch: chan[{N}] = channel(11)
	for i in 0..11 {{ send(ch, xs[i]) }}
	for i in 0..11 {{ if let v = receive(ch) {{ s += {s_}(v)+"," }} }}
	print("chan "+s)
	s = ""
	for v in freeze(xs) {{ s += {s_}(v)+"," }}
	print("freeze "+s)
	s = ""
	for v in wait(spawn same(xs)) {{ s += {s_}(v)+"," }}
	print("spawn "+s)
	s = {s_}(wait(spawn same({mk_}(4))))+","+{s_}(wait(spawn same({mk_}(5))))
	print("one "+s)
	s = ""
	for v in copy(xs) {{ s += {s_}(v)+"," }}
	print("copy "+s)
	let m: {{int: {N}}} = {{}}
	for i in 0..11 {{ m[i] = {mk_}(i+1) }}
	let cm: chan[{{int: {N}}}] = channel(1)
	send(cm, m)
	s = ""
	if let g = receive(cm) {{ for i in 0..11 {{ s += {s_}(g[i])+"," }} }}
	print("map "+s)
	let initial = {mk_}(0)
	let out = map(range(0, 40), i => initial)
	parallel for i in 0..40 {{ out[i] = {mk_}(i) }}
	s = ""
	for v in out {{ s += {s_}(v)+"," }}
	print("parallel "+s)
	xs[3] = xs[7]
	insert(xs, 2, {mk_}(8))
	remove(xs, 5)
	s = ""
	for v in xs[1..9] {{ s += {s_}(v)+"," }}
	print("array "+s)
}}
''')
    return '\n'.join(out+b)+'\nfn main() {\n'+''.join(f'\tgo{q}()\n' for q in range(n+1))+'}\n'
def mk(t,r,names):
    if t.endswith('?'): return f'mo_{t[:-1]}(i+{r.randint(0,5)})'
    if t in names: return f'mk_{t}(i+{r.randint(0,5)})'
    return val(t,r)
def run(*a):
    p=subprocess.run(['perl',LIMIT,'120',*a],capture_output=True,env=env,cwd=D)
    if p.returncode==124: print(p.stderr.decode(errors='replace')[-6000:],flush=True)
    return p.returncode,p.stdout+p.stderr[-3000:]
t0=time.time();n=bad=inv=0
while more():
    seed=seed0+n;n+=1
    f=f'{D}/p{seed}.fdg';open(f,'w',newline='\n').write(program(random.Random(seed)))
    c=run(F,'check',f)
    if c[0]: 
        inv+=1
        if inv<4: print('FAIL the generator wrote an invalid program, seed',seed,c[1][:700].decode())
        continue
    want=run(F,'run','--interpret',f); got={'run':run(F,'run',f)}
    for m in([],['--release'],['-g']):
        x=f'{D}/p{seed}'+EXE;b=run(F,'build',*m,f,'-o',x); got[str(m)]=run(x) if b[0]==0 else (b[0],b[1][:500])
    if asan:
        run(F,'build','--release','--emit-c',f'{D}/p{seed}.c',f,'-o',x)
        b=run('clang','-O1','-g','-w','-fsanitize=address,undefined',f'{D}/p{seed}.c','-o',x,'-lm'); got['asan']=run(x) if b[0]==0 else b
    d=[k for k,v in got.items() if v!=want]
    if want[0] or d:
        bad+=1; print('FAIL seed',seed,'interp',want[0],[(k,got[k][0],got[k][1][-200:]) for k in d][:2]); sys.stdout.flush()
    else:
        for e in('.fdg',EXE,'.c'):
            try: os.remove(f'{D}/p{seed}{e}')
            except OSError: pass
print('programs',n,'invalid',inv,'bad',bad)
sys.exit(bad>0 or inv>0)
