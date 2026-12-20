"""Validate every repetition before picking a time or memory value."""

import statistics


def record(outputs, language, value, workload):
    if outputs.setdefault(language, value) != value:
        raise ValueError(f"{workload}: {language} changed its output between runs")


def checked_times(run, command, expected, repeats):
    times = []
    for i in range(repeats + 1):
        seconds, _, _, output = run(command)  # time, peak KB, joules, stdout
        if output != expected:
            raise ValueError(f"{command}: output differs from reference at run {i}")
        if i:  # exclude the first launch of the binary
            times.append(seconds)
    return times


def paired_medians(timed, commands, repeats):
    """Check each output, reverse order every round and exclude the first launch of each executable."""
    if repeats < 1:
        raise ValueError("need at least one measured round")
    times = {name: [] for name in commands}
    reference = None
    for i in range(repeats + 1):
        for name in (reversed(commands) if i % 2 else commands):
            seconds, answer = timed(commands[name])
            if reference is not None and answer != reference:
                raise ValueError(f"run {i}, {name}: {answer!r}, expected {reference!r}")
            reference = answer
            if i:
                times[name].append(seconds)
    return {k: statistics.median(v) for k, v in times.items()}
