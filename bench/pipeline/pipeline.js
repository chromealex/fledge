// Filters, changes and adds up five million numbers, 20 times with another limit.
const xs = Array.from({ length: 5000000 }, (_, i) => (i * 7919) % 1000003);
let total = 0;
for (let r = 1; r <= 20; r++) {
  const low = r * 40000;
  total += xs.filter((x) => x > low).map((x) => (x * r) % 1000).reduce((s, v) => s + v, 0);
}
console.log(total);
