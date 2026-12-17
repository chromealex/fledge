"""Stops the server that gen.py started and removes its folder."""
import os, shutil, subprocess, sys

d = sys.argv[1]
home = open(os.path.join(d, "home.txt")).read()
pg = open(os.path.join(d, "pg_ctl.txt")).read()
subprocess.run([f"{pg}/pg_ctl", "-D", f"{home}/data", "-m", "immediate", "stop"], capture_output=True, env=dict(os.environ, LC_ALL="C"))
shutil.rmtree(home, ignore_errors=True)
