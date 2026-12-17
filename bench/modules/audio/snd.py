# audio workloads with numpy; see snd.fdg. numpy's sin and sums round differently, so the totals differ a little.
import sys
import numpy as np

RATE = 44100


def tone(freq, shape):
    ph = (np.arange(RATE) * (freq / RATE)) % 1.0
    if shape == 1:
        return np.where(ph < 0.5, 1.0, -1.0).astype(np.float32)
    if shape == 2:
        return (2 * ph - 1).astype(np.float32)
    if shape == 3:
        return np.where(ph < 0.5, 4 * ph - 1, 3 - 4 * ph).astype(np.float32)
    return np.sin(2 * np.pi * ph).astype(np.float32)


n = int(sys.argv[2])
if sys.argv[1] == "tones":
    print(sum(int(tone(100.0 + (i % 50) * 10.0, i % 4).sum(dtype=np.float64) * 1000.0) for i in range(n)))
else:
    parts = [tone(220.0 + i * 55.0, i % 4) for i in range(8)]
    track = np.zeros((RATE * 60, 2), dtype=np.float32)
    for i in range(n):
        at = int(np.floor(((i % 59) + (i % 7) * 0.1) * RATE + 0.5))
        src = parts[i % 8][: RATE * 60 - at]
        track[at:at + len(src)] += (src * np.float32(0.01))[:, None]
    track *= np.float32(0.5)
    print(int(track.sum(dtype=np.float64) * 1000.0))
