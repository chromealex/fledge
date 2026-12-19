// psort: parallel merge sort (Parallel.Invoke for halves and merges, Array.Sort leaves); sum and five samples.
static class Psort
{
    const int Leaf = 1 << 16, SerialMerge = 1 << 15;

    // sorts a[lo..hi); the result lands in b if toB, else in a (b is scratch)
    static void Sort(int[] a, int[] b, int lo, int hi, bool toB)
    {
        if (hi - lo <= Leaf)
        {
            Array.Sort(a, lo, hi - lo);
            if (toB) Array.Copy(a, lo, b, lo, hi - lo);
            return;
        }
        int mid = lo + (hi - lo) / 2;
        Parallel.Invoke(Program.Options, () => Sort(a, b, lo, mid, !toB), () => Sort(a, b, mid, hi, !toB));
        if (toB) Merge(a, lo, mid, a, mid, hi, b, lo);
        else Merge(b, lo, mid, b, mid, hi, a, lo);
    }

    // merges x[xl..xh) and y[yl..yh) into dst from at, splitting the larger run in parallel
    static void Merge(int[] x, int xl, int xh, int[] y, int yl, int yh, int[] dst, int at)
    {
        if (xh - xl < yh - yl) { (x, xl, xh, y, yl, yh) = (y, yl, yh, x, xl, xh); }
        if (xh - xl + yh - yl <= SerialMerge)
        {
            while (xl < xh && yl < yh) dst[at++] = y[yl] < x[xl] ? y[yl++] : x[xl++];
            while (xl < xh) dst[at++] = x[xl++];
            while (yl < yh) dst[at++] = y[yl++];
            return;
        }
        int xm = xl + (xh - xl) / 2;
        int ym = LowerBound(y, yl, yh, x[xm]);
        int am = at + (xm - xl) + (ym - yl);
        dst[am] = x[xm];
        Parallel.Invoke(Program.Options, () => Merge(x, xl, xm, y, yl, ym, dst, at),
                        () => Merge(x, xm + 1, xh, y, ym, yh, dst, am + 1));
    }

    static int LowerBound(int[] a, int lo, int hi, int v)
    {
        while (lo < hi) { int m = lo + (hi - lo) / 2; if (a[m] < v) lo = m + 1; else hi = m; }
        return lo;
    }

    public static void Run(string arg)
    {
        int n = int.Parse(arg);
        var a = new int[n];
        Parallel.For(0, n, Program.Options, i => a[i] = (int)(Program.Fmix32((uint)i) >> 1));
        Sort(a, new int[n], 0, n, false);
        long sum = 0;
        foreach (var v in a) sum += v;
        Console.WriteLine($"{sum} {a[0]} {a[n / 4]} {a[n / 2]} {a[3 * n / 4]} {a[n - 1]}");
    }
}
