# matmul of bench/matmul in f32 with numpy (float32 arrays, its matrix product). Argument: n (default 800).
import sys
import numpy as np
n = int(sys.argv[1]) if len(sys.argv) > 1 else 800
i = np.arange(n * n)
a = (i % 7).astype(np.float32).reshape(n, n)
b = (i % 5).astype(np.float32).reshape(n, n)
c = a @ b
print(int(c.astype(np.float64).sum()))
