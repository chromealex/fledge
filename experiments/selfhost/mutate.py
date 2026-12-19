# broken inputs: one to three random edits with pieces that matter to a lexer or an expression parser
import random,os,sys
random.seed(7)
P=['"','$"','@"','$@"','{','}','{{','}}','\\','\\q','\\(x)','\'',"'a'","'ab'","'é'",'`','`a ${x} b`','0x','0b12','0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF','1.5f','2d','3abc','1e400','é','—','#','r"a"','::','::new(',' as i64','->','=>','lambda x: ','|a| ','new ','try ','f"x"','format!(','<int>(','[int](',' ?? ','?','..',':','\n','(',')','[',']',',',' < ',' == ','-','- ','340282366920938463463374607431768211455','340282366920938463463374607431768211456','170141183460469231731687303715884105728','\r','_','!','~','spawn ','return ']
def mut(s):
    for _ in range(random.randint(1,3)):
        i=random.randint(0,len(s)); k=random.random()
        if k<.65: s=s[:i]+random.choice(P)+s[i:]
        elif k<.9: s=s[:i]+s[i+random.randint(1,6):]
        else: s=s[:i]
    return s
os.makedirs('mut',exist_ok=True)
files=[open(f,encoding='utf-8',newline='').read() for f in open('files.txt').read().split()]
for n in range(4000):
    s=random.choice(files); i=random.randint(0,len(s)); s=s[i:i+random.choice([40,200,1000,4000])]
    open(f'mut/{n}.fdg','w',encoding='utf-8',newline='').write(mut(s))
c=open('corpus.txt',encoding='utf-8',newline='').read().split('\x01')
c=[x for x in c if len(x)<4000]
open('mutc.txt','w',encoding='utf-8',newline='').write('\x01'.join(mut(random.choice(c)).replace('\x01','') for _ in range(60000)))
