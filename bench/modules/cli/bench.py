"""Benchmark of the module cli: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: json.py or log/text.py could hide a module of Python
from workloads import run

NOTES = 'parse: 100,000 command lines against 8 options (cli.parse_args, clap with derive, argparse, util.parseArgs, OptionParser). help: declare the options and make the --help text, 20,000 times (Node has no help text).'
run(os.path.dirname(os.path.abspath(__file__)), "cli", NOTES)
