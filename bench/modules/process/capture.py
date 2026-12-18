# Runs `cat` on a 20 MB file 10 times and keeps its output (subprocess); prints the total length.
import subprocess, sys

print(sum(len(subprocess.run(["cat", sys.argv[1] + "/big.txt"], capture_output=True).stdout) for _ in range(10)))
