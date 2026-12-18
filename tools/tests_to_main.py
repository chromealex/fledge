# turns every test block into a function called from main, to run the same suite through `fledge build`;
# it returns `!`, so that `?` and `fail` work as in a test
import re,sys
s=open(sys.argv[1], encoding='utf-8', newline='').read(); n=0
def f(m):
    global n; n+=1; return f"fn t{n}() -> ! {{"
s=re.sub(r'^test ".*" \{',f,s,flags=re.M)
s=re.sub(r'fn main\(\) \{\n',lambda m:m.group(0)+''.join(f"    t{i}()?\n" for i in range(1,n+1)),s)
open(sys.argv[2], 'w', encoding='utf-8', newline='').write(s)
