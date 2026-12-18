import subprocess, sys, collections, os
repo=sys.argv[1]; rev=sys.argv[2]
ls=subprocess.run(['git','-C',repo,'ls-tree','-r',rev],capture_output=True,text=True).stdout.splitlines()
exts={'.cpp','.cc','.cxx','.h','.hpp','.hh','.inl','.c','.mm','.m','.metal','.glsl','.vert','.frag','.comp','.hlsl','.java','.kt','.lua','.py','.js','.ts','.wgsl','.cmake','.swift'}
items=[]
for l in ls:
    meta,path=l.split('\t',1)
    mode,typ,sha=meta.split()
    if typ!='blob': continue
    e=os.path.splitext(path)[1].lower()
    if path.endswith('CMakeLists.txt'): e='.cmake'
    if e in exts: items.append((path,sha,e))
p=subprocess.Popen(['git','-C',repo,'cat-file','--batch'],stdin=subprocess.PIPE,stdout=subprocess.PIPE)
out=open(sys.argv[3],'w')
for path,sha,e in items:
    p.stdin.write((sha+'\n').encode()); p.stdin.flush()
    hdr=p.stdout.readline().split()
    size=int(hdr[2]); data=p.stdout.read(size); p.stdout.read(1)
    n=data.count(10); out.write("%d\t%s\t%s\n"%(n,e,path))
