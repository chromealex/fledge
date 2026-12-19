"""Time that the fuzzers really ran. A campaign shares the machine: it is stopped (SIGSTOP) while a benchmark runs,
and the machine may sleep. Wall-clock time that passes meanwhile is neither fuzzing time nor time that a program took:
it once made 25 hours of fuzzing look like 75, and gave findings that were only timeouts."""
import subprocess
import tempfile
import threading
import time

_active = 0.0
_started = False


def start():
    """Starts the clock of this process (call it after a fork)."""
    global _started, _active
    _active, _started = 0.0, True
    threading.Thread(target=_tick, daemon=True).start()


def _tick():
    global _active
    last = time.time()
    while True:
        time.sleep(0.25)
        now = time.time()
        _active += max(0.0, min(now - last, 2.0))
        last = now


def active():
    """Seconds that this process ran since start()."""
    assert _started
    return _active


def goes_on(hours, wall, start, less=0.0):
    """Whether a fuzzer that began at `start` (time.time()) still has time: `hours` of active time without `less`
    seconds (flag --active, for runs whose hours are counted), or of wall-clock time (a campaign that must end)."""
    return time.time() - start < hours * 3600 if wall else active() - less < hours * 3600


def run(cmd, inp=None, timeout=10, env=None, cwd=None):
    """Like subprocess.run with captured output: (exit code or 'timeout', stdout, stderr); time when this process
    was stopped does not count."""
    # files, not pipes: communicate() cannot go on with its input after a timeout, and a pipe that a child of a killed
    # process holds never ends
    with tempfile.TemporaryFile() as i, tempfile.TemporaryFile() as o, tempfile.TemporaryFile() as e:
        i.write(inp or b"")
        i.seek(0)
        p = subprocess.Popen(cmd, stdin=i, stdout=o, stderr=e, env=env, cwd=cwd)
        used = 0.0
        while True:
            t0 = time.time()
            try:
                rc = p.wait(timeout=min(1.0, timeout))
                break
            except subprocess.TimeoutExpired:
                used += min(time.time() - t0, 2.0)
                if used >= timeout:
                    p.kill()
                    p.wait()
                    rc = "timeout"
                    break
        o.seek(0)
        e.seek(0)
        return rc, o.read(), e.read()
