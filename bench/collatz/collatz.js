let best = 0;
let bestN = 0;
for (let i = 1; i < 5000000; i++) {
  let n = i; // can pass 2^32, so no bit operations
  let steps = 0;
  while (n !== 1) {
    n = n % 2 === 0 ? n / 2 : 3 * n + 1;
    steps++;
  }
  if (steps > best) {
    best = steps;
    bestN = i;
  }
}
console.log(bestN);
