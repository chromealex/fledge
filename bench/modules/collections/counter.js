const c = new Map();
let x = 1;
for (let i = 0; i < 5000000; i++) {
  x = x * 48271 % 2147483647;
  const k = x % 100000;
  c.set(k, (c.get(k) || 0) + 1);
}
const top = [...c.values()].sort((a, b) => b - a).slice(0, 5);
console.log([c.size, ...top].join(" "));
