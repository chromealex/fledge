#!/bin/bash
# A private PostgreSQL server for the TechEmpower tests: tools/pg.sh start|stop. Data in target/public-techempower/pg,
# port 54330, the suite's database hello_world with user benchmarkdbuser (toolset/databases/postgres).
set -e
export LC_ALL=C
here=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$here/../../.." && pwd)
data=$root/target/public-techempower/pg
pg=/opt/homebrew/opt/postgresql@17/bin
port=54330
case "$1" in
start)
	if [ ! -d "$data" ]; then
		mkdir -p "$data"
		"$pg/initdb" -D "$data" -U postgres -A trust >/dev/null
		# settings of the suite's postgresql.conf that apply to this version and machine
		cat >>"$data/postgresql.conf" <<CONF
listen_addresses = '127.0.0.1'
port = $port
unix_socket_directories = '$data'
max_connections = 2000
ssl = false
shared_buffers = 256MB
work_mem = 64MB
maintenance_work_mem = 512MB
wal_level = minimal
synchronous_commit = off
checkpoint_completion_target = 0.9
max_wal_senders = 0
random_page_cost = 2
effective_cache_size = 8GB
max_pred_locks_per_transaction = 256
CONF
		"$pg/pg_ctl" -D "$data" -l "$data/log" -w start >/dev/null
		"$pg/psql" -q -h 127.0.0.1 -p $port -U postgres -c "CREATE USER benchmarkdbuser WITH PASSWORD 'benchmarkdbpass'" \
			-c "CREATE DATABASE hello_world OWNER benchmarkdbuser"
		# the suite's create-postgres.sql without the pg_stat_statements extension (statistics only)
		grep -v pg_stat_statements "$here/upstream/repo/toolset/databases/postgres/create-postgres.sql" |
			"$pg/psql" -q -h 127.0.0.1 -p $port -U benchmarkdbuser hello_world >/dev/null
	elif ! "$pg/pg_ctl" -D "$data" status >/dev/null 2>&1; then
		"$pg/pg_ctl" -D "$data" -l "$data/log" -w start >/dev/null
	fi
	echo "postgres://benchmarkdbuser:benchmarkdbpass@127.0.0.1:$port/hello_world" ;;
stop) "$pg/pg_ctl" -D "$data" -m fast stop >/dev/null 2>&1 || true ;;
esac
