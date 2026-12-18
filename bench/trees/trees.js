// Builds and walks many binary trees (the "binary trees" benchmark).
function build(depth) {
  if (depth === 0) return { kids: [] };
  return { kids: [build(depth - 1), build(depth - 1)] };
}

function size(t) {
  if (t.kids.length === 0) return 1;
  return 1 + size(t.kids[0]) + size(t.kids[1]);
}

const top = 16;
const longLived = build(top);
for (let depth = 4; depth <= top; depth += 4) {
  const rounds = 1 << (top - depth + 4);
  let total = 0;
  for (let i = 0; i < rounds; i++) total += size(build(depth));
  console.log(`${rounds} trees of depth ${depth}: ${total}`);
}
console.log(size(longLived));
