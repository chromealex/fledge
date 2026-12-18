// Writes a million lines of CSV into one text, then splits, changes and joins them.
const next = (x) => (Math.imul(x, 1103515245) + 12345) & 0x7fffffff; // low 31 bits of x * a + c

let csv = "";
let x = 42;
for (let i = 0; i < 1000000; i++) {
  x = next(x);
  csv += `${i},item${x % 5000},${Math.floor(x / 5000) % 1000}\n`;
}
console.log(csv.length);

let total = 0;
const out = [];
for (const line of csv.trim().split("\n")) {
  const cells = line.split(",");
  const price = parseInt(cells[2]);
  if (price >= 100) {
    total += price;
    out.push(cells[1].toUpperCase() + "=" + cells[2]);
  }
}
const result = out.join(";");
console.log(total);
console.log(result.length);
console.log(result.slice(0, 60));
