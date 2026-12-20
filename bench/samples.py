"""Validate every repetition before picking a time or memory value."""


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
