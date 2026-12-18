// Sorts a million people by score, then by name.
function check(people) {
  let h = 0;
  for (const p of people) h = (h * 31 + p.id) % 1000000007;
  return h;
}

const next = (x) => (Math.imul(x, 1103515245) + 12345) & 0x7fffffff; // low 31 bits of x * a + c

const people = [];
let x = 42;
for (let i = 0; i < 1000000; i++) {
  x = next(x);
  people.push({ id: i, score: Math.floor(x / 1024) % 100000, name: "user" + (x % 900000) });
}
people.sort((a, b) => b.score - a.score);
console.log(check(people));
people.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
console.log(check(people));
