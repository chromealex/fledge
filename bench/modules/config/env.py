# Reads a .env file of 200,000 variables by hand (Python has no .env reader); prints their number and the total length of the values.
import sys

env = {}
with open(sys.argv[1] + "/app.env", encoding="utf-8") as f:
    for line in f:
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("export "):
            line = line[7:]
        k, v = line.split("=", 1)
        v = v.strip()
        if len(v) >= 2 and v[0] in "\"'" and v[-1] == v[0]:
            v = v[1:-1]
        env[k.strip()] = v
print(len(env), sum(len(v) for v in env.values()))
