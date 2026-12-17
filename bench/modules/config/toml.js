// Reads 2.5 MB of TOML (Bun.TOML: Bun only, Node has no TOML); prints the number of servers, the sum of their ports and of their cpus.
const fleet = Bun.TOML.parse(await Bun.file(process.argv[2] + "/servers.toml").text());
const servers = fleet.servers;
let ports = 0, cpus = 0;
for (const s of servers) {
  ports += s.port;
  cpus += s.limits.cpu;
}
console.log(servers.length, ports, cpus);
