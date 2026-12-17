"""Writes servers.toml (about 2.5 MB, 20,000 [[servers]] tables) and app.env (200,000 variables) into the folder given."""
import os, random, sys

rnd = random.Random(3)
out = sys.argv[1]
with open(os.path.join(out, "servers.toml"), "w") as f:
    f.write('# servers of the benchmark\ntitle = "fleet"\nversion = 3\n\n[defaults]\ntimeout = 30\nretries = 2\n')
    for i in range(20000):
        tags = ", ".join(f'"{rnd.choice(["web", "db", "cache", "edge", "batch"])}"' for _ in range(rnd.randint(1, 4)))
        f.write(f'\n[[servers]]\nname = "srv-{i}"  # host\nip = "10.{i // 65536}.{i // 256 % 256}.{i % 256}"\n'
                f'port = {rnd.randint(1024, 65535)}\nweight = {rnd.randint(1, 1000) / 10}\nactive = {"true" if rnd.random() < 0.8 else "false"}\n'
                f'tags = [{tags}]\nlimits = {{ cpu = {rnd.randint(1, 64)}, mem = {rnd.randint(1, 512) * 256} }}\n')
with open(os.path.join(out, "app.env"), "w") as f:
    for i in range(200000):
        k = f"APP_SETTING_{i}"
        r = rnd.random()
        if r < 0.2:
            f.write(f'# comment {i}\n{k}="quoted value {i} with spaces"\n')
        elif r < 0.3:
            f.write(f"export {k}='literal {i}'\n")
        else:
            f.write(f"{k}=value-{rnd.randint(0, 10**9)}\n")
