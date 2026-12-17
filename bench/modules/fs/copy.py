# Copies a tree of 20,000 files, counts the copies, and removes them.
import os, shutil, sys

to = sys.argv[1] + "/copy"
shutil.copytree(sys.argv[1] + "/tree", to)
print(sum(len(files) for _, _, files in os.walk(to)))
shutil.rmtree(to)
