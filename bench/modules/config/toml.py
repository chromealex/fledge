# Reads 2.5 MB of TOML (tomllib, Python 3.11); prints the number of servers, the sum of their ports and of their cpus.
import sys, tomllib

with open(sys.argv[1] + "/servers.toml", "rb") as f:
    fleet = tomllib.load(f)
servers = fleet["servers"]
print(len(servers), sum(s["port"] for s in servers), sum(s["limits"]["cpu"] for s in servers))
