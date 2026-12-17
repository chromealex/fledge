# Runs `echo` 1,000 times and keeps what it writes (subprocess); prints the total length.
import subprocess

print(sum(len(subprocess.run(["echo", "run", str(i)], capture_output=True).stdout) for i in range(1000)))
