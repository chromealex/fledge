// Counts the words of a generated text and prints the most frequent ones.
function word(k) {
  let s = "";
  let n = k;
  while (true) {
    s += String.fromCharCode(97 + (n % 26));
    n = Math.floor(n / 26);
    if (n === 0) return s;
  }
}

// x * 1103515245 needs 62 bits; modulo 2^31 only the low 32 bits of the product matter
const next = (x) => (Math.imul(x, 1103515245) + 12345) & 0x7fffffff;

const words = [];
let x = 42;
for (let i = 0; i < 3000000; i++) {
  x = next(x);
  words.push(word((Math.floor(x / 64) % 300) * (Math.floor(x / 65536) % 300)));
}
const text = words.join(" ");

const counts = new Map();
for (const w of text.split(" ")) counts.set(w, (counts.get(w) ?? 0) + 1);
const top = [...counts.keys()];
top.sort((a, b) => counts.get(b) - counts.get(a) || (a < b ? -1 : a > b ? 1 : 0));
console.log(top.length);
for (const w of top.slice(0, 10)) console.log(w + " " + counts.get(w));
