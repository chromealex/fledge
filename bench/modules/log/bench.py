"""Benchmark of the module log: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: json.py or log/text.py could hide a module of Python
from workloads import run

NOTES = 'text: 200,000 messages with a field to a file, a quarter below the level. jsonl: 200,000 messages as JSON lines (log; log with simplelog and with a small serde_json logger; logging, error_log, Logger; Node has no logger: a write per line). All write each line at once. simplelog spends most of its time finding the local time zone for each line.'
run(os.path.dirname(os.path.abspath(__file__)), "log", NOTES)
