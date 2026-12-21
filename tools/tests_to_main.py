# turns every test block into a function called from main, to run the same suite through `fledge build`;
# it returns `!`, so that `?` and `fail` work as in a test
import re,sys
s=open(sys.argv[1], encoding='utf-8', newline='').read(); n=0
def f(m):
    global n; n+=1; return f"fn t{n}() -> ! {{"
s=re.sub(r'^test ".*" \{',f,s,flags=re.M)
calls=''.join(f"    t{i}()?\n" for i in range(1,n+1))
s,k=re.subn(r'^fn main\(\) \{(\n|\}$)',lambda m:"fn main() {\n"+calls+m.group(1).strip("\n"),s,flags=re.M)
# a script (spec/short.md): its statements are main, and the calls come after them
if n and k==0 and not re.search(r'^fn main\(', s, flags=re.M): s=s.rstrip("\n")+"\n"+calls.replace("    ", "")
elif n and k!=1: sys.exit(f"{sys.argv[1]}: no `fn main() {{` to call its tests from")
open(sys.argv[2], 'w', encoding='utf-8', newline='').write(s)
