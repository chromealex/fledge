# compares two dumps; floats by value, since Rust writes 1e-5 where Fledge writes 1e-05
import sys,re
fl=re.compile(r'Float (\S+?)(?=\)|$|\s)')
n=lambda l: fl.sub(lambda m:'Float '+repr(float(m[1])),l)
a,b=(open(f,encoding='utf-8',errors='surrogateescape').read().split('\n') for f in sys.argv[1:3])
bad=[(i,x,y) for i,(x,y) in enumerate(zip(a,b)) if x!=y and n(x)!=n(y)]
print('lines',len(a),len(b),'different',len(bad))
for i,x,y in bad[:int(sys.argv[3]) if len(sys.argv)>3 else 6]: print(i,'\n F',x[:300],'\n R',y[:300])
