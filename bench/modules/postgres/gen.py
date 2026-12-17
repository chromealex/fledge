"""Starts a PostgreSQL server of its own (initdb into a temporary folder, a Unix socket, a free port, no root),
writes how to reach it to url.txt, and fills the table users with 50,000 rows. stop.py stops the server."""
import glob, os, random, shutil, socket, subprocess, sys, tempfile

d = sys.argv[1]
bins = [os.path.dirname(p) for p in [shutil.which("pg_ctl") or ""] + sorted(glob.glob("/opt/homebrew/opt/postgresql@*/bin/pg_ctl"))
        + sorted(glob.glob("/usr/lib/postgresql/*/bin/pg_ctl")) if p]
if not bins:
    sys.exit("postgres benchmarks need the PostgreSQL server programs: brew install postgresql@17 / apt install postgresql")
pg = bins[0]
env = dict(os.environ, LC_ALL="C")
home = tempfile.mkdtemp(prefix="fdgpg")  # short: a socket path has at most 103 bytes
open(os.path.join(d, "home.txt"), "w").write(home)
s = socket.socket()
s.bind(("127.0.0.1", 0))
port = s.getsockname()[1]
s.close()
subprocess.run([f"{pg}/initdb", "-D", f"{home}/data", "-A", "trust", "-U", "fledge", "-E", "UTF8", "--no-locale"], env=env, check=True, capture_output=True)
subprocess.run([f"{pg}/pg_ctl", "-D", f"{home}/data", "-o", f"-p {port} -k {home} -c listen_addresses='' -c fsync=off", "-l", f"{home}/log", "-w", "start"],
               env=env, check=True, capture_output=True)
open(os.path.join(d, "pg_ctl.txt"), "w").write(pg)
url = f"host={home} port={port} user=fledge dbname=postgres"
open(os.path.join(d, "url.txt"), "w").write(url)
random.seed(1)
rows = "".join(f"user{i}\t{random.randrange(18, 90)}\t{random.randrange(10000) / 100}\n" for i in range(50000))
sql = ("create table users(id serial primary key, name text not null, age int not null, score float8 not null);\n"
       "copy users(name, age, score) from stdin;\n" + rows + "\\.\nanalyze users;\n")
subprocess.run([f"{pg}/psql", "-q", "-v", "ON_ERROR_STOP=1", "-h", home, "-p", str(port), "-U", "fledge", "-d", "postgres"],
               input=sql, text=True, env=env, check=True, capture_output=True)
