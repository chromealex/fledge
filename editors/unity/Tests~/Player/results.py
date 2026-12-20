"""Print paired Unity timing medians, retaining all first-use samples in a CSV."""
import csv
from pathlib import Path
from statistics import median
import sys


def parse(path):
    markers = {}
    draws = {}
    ok = False
    for line in path.read_text().splitlines():
        if line.startswith("MARK "):
            name, rest = line[5:].split(" ", 1)
            marker, duration, count = rest.rsplit(" ", 2)
            markers[name, marker] = float(duration) / 1e6, int(count)
        if line.startswith("DRAW "):
            _, name, first, warm, error, nonflat, altered = line.split()
            if float(error) > 2 or min(int(nonflat), int(altered)) < 256:
                raise ValueError(f"{path}: bad output for {name}")
            draws[name] = float(first), float(warm), int(error)
        if line == "PLAYER_BENCH_OK":
            ok = True
    if not ok or not {"StandardUnity", "StandardFledge"} <= draws.keys():
        raise ValueError(f"{path}: incomplete run")
    for name in draws:
        gpu, count = markers[name, "Shader.CreateGPUProgram"]
        pipe, calls = markers[name, "GpuProgramMetal.GetCachedPipeline"]
        if not count or not calls:
            raise ValueError(f"{path}: missing samples for {name}")
        yield [int(path.stem), name, gpu, pipe, *draws[name], count, calls]


def main(root):
    paths = sorted(root.glob("[0-9]*.log"), key=lambda p: int(p.stem))
    if not paths or len(paths) % 2:
        raise ValueError("Use an even number of complete Player runs")
    rows = [row for path in paths for row in parse(path)]
    with (root / "samples.csv").open("w", newline="") as out:
        writer = csv.writer(out)
        writer.writerow(["run", "shader", "gpu_program_ms", "pipeline_ms", "first_readback_ms",
                         "warm_readback_ms", "max_channel_difference", "program_samples", "pipeline_samples"])
        writer.writerows(rows)
    print("Medians in ms. GPU program / pipeline lookup / first draw / warm draw")
    for key in sorted({r[1] for r in rows}):
        group = [r for r in rows if r[1] == key]
        if len(group) != len(paths):
            raise ValueError(f"Unpaired measurements for {key}")
        print(key, *(f"{median(col):.6f}" for col in list(zip(*group))[2:6]))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
