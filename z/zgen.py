import random,sys
r=random.Random(int(sys.argv[1])); N=700
def ex(d,t):
    c=r.random()
    if d==0 or c<.12:
        k=r.randrange(9); w='f64' if t=='d' else 'f32'
        return [f'{w}(0.0)',f'{w}(0.0)',f'{w}(-0.0)',f'{w}(n)',f'{w}(n)',f'{w}(m)',f'{w}(u)',f'{w}(1.0)',f'{"zd" if t=="d" else "zf"}'][k]
    if c<.22: return f'(-{ex(d-1,t)})'
    if c<.28: return f'abs({ex(d-1,t)})'
    if c<.33: return f'floor({ex(d-1,t)})'
    if c<.38: return f'{"idd" if t=="d" else "idf"}({ex(d-1,t)})'
    if c<.43: return f'{"subd" if t=="d" else "subf"}({ex(d-1,t)}, {ex(d-1,t)})'
    if c<.47: return f'{"f64" if t=="d" else "f32"}({ex(d-1,"f" if t=="d" else "d")})'
    return f'({ex(d-1,t)} {r.choice("++---*")} {ex(d-1,t)})'
print('''fn idd(x: f64) -> f64 { return x }
fn idf(x: f32) -> f32 { return x }
fn subd(x: f64, y: f64) -> f64 { return x - y }
fn subf(x: f32, y: f32) -> f32 { return x - y }
''')
for b in range(N//50):
    print(f'fn part{b}(n: int, m: long, u: u64) {{\n\tlet zd = f64(0.0)\n\tlet zf = f32(0.0)')
    for i in range(50):
        t=r.choice('df'); print(f'\tprint({ex(r.randint(1,4),t)})')
    print('}\n')
print('fn main() {\n\tlet n = len(args())')
for b in range(N//50): print(f'\tpart{b}(n, long(n), u64(n))')
print('}')
