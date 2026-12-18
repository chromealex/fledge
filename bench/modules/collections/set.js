const s = new Set();
let x = 1;
for (let i = 0; i < 2000000; i++) {
  x = x * 48271 % 2147483647;
  s.add(x % 1000000);
}
let hits = 0;
for (let i = 0; i < 2000000; i++) {
  x = x * 48271 % 2147483647;
  if (s.has(x % 1000000)) hits++;
}
for (let i = 0; i < 500000; i++) {
  x = x * 48271 % 2147483647;
  s.delete(x % 1000000);
}
console.log(s.size + " " + hits);
