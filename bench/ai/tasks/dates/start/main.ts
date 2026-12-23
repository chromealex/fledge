const MONTHS = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

function leap(y: number): boolean {
  return y % 4 === 0;
}

function days(date: string): number {
  const [y, m, d] = date.split("-").map(Number);
  let n = 0;
  for (let year = 1; year < y; year++) n += leap(year) ? 366 : 365;
  for (let month = 1; month < m; month++) {
    n += MONTHS[month - 1];
    if (month === 2 && leap(y)) n += 1;
  }
  return n + d - 1;
}

const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
for (const raw of text.split("\n")) {
  const line = raw.trim();
  if (line === "") continue;
  const [a, b] = line.split(/\s+/);
  console.log(Math.abs(days(b) - days(a)));
}
