// The C interface from C# (P/Invoke), with declarations written by hand from geo.h; prints want.txt.
using System;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;

[StructLayout(LayoutKind.Sequential)]
unsafe struct Str { public byte* Ptr; public long Len; }

[StructLayout(LayoutKind.Sequential)]
unsafe struct IntArr { public int* Ptr; public long Len; }

[StructLayout(LayoutKind.Sequential)]
struct Vec3 { public float X, Y, Z; }

[StructLayout(LayoutKind.Sequential)]
unsafe struct Vec3Arr { public Vec3* Ptr; public long Len; }

[StructLayout(LayoutKind.Sequential)]
struct Body { public double Mass; public Vec3 Pos; public int Id; public byte Alive; public byte Shape; } // bool is one byte in C

[StructLayout(LayoutKind.Sequential)]
unsafe struct FnInt { public delegate* unmanaged[Cdecl]<void*, int, int> Fn; public void* Ctx; }

static unsafe class Host {
    const string Lib = "geo";
    [DllImport(Lib)] static extern uint geo_abi_version();
    [DllImport(Lib)] static extern int add(int a, int b);
    [DllImport(Lib)] static extern long mul_long(long a, long b);
    [DllImport(Lib)] static extern double mix(ulong a, double b, float c, byte d);
    [DllImport(Lib)] static extern Str greet(Str name);
    [DllImport(Lib)] static extern Body heavier(Body a, Body b);
    [DllImport(Lib)] static extern void scale_all(Vec3Arr ps, float k);
    [DllImport(Lib)] static extern int parse_pos(Str s, int* result);
    [DllImport(Lib)] static extern int item(IntArr xs, int i);
    [DllImport(Lib)] static extern int apply(FnInt f, int x);
    [DllImport(Lib)] static extern FnInt adder(int n);
    [DllImport(Lib)] static extern IntArr evens(int n);
    [DllImport(Lib)] static extern void geo_keep();
    [DllImport(Lib)] static extern void geo_thread_end();
    [DllImport(Lib)] static extern byte* geo_error();

    // a copy: what Fledge gives lives until the next call on this thread
    static string Text(Str s) => Encoding.UTF8.GetString(s.Ptr, (int)s.Len);
    static string Error() => Marshal.PtrToStringUTF8((IntPtr)geo_error()) ?? "";

    static Str Greet(string name) {
        fixed (byte* p = Encoding.UTF8.GetBytes(name)) return greet(new Str { Ptr = p, Len = Encoding.UTF8.GetByteCount(name) });
    }

    static int Parse(string s, out int value) {
        int v = 0, st;
        fixed (byte* p = Encoding.UTF8.GetBytes(s)) st = parse_pos(new Str { Ptr = p, Len = s.Length }, &v);
        value = v;
        return st;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(System.Runtime.CompilerServices.CallConvCdecl) })]
    static int Next(void* ctx, int x) {
        *(int*)ctx += x;
        return x + 1;
    }

    static void Main() {
        if (geo_abi_version() != 1) throw new InvalidOperationException("Incompatible Fledge ABI");
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        Console.OutputEncoding = new UTF8Encoding(false);
        Console.WriteLine($"numbers: {add(20, 22)} {mul_long(3000000000, 2)} {mix(1, 2.5, 1, 1)}");
        string g = Text(Greet("Жук"));
        Console.WriteLine($"text: {g} {Encoding.UTF8.GetByteCount(g) - 2}");
        var b = new Body { Mass = 4, Id = 3, Shape = 2 };
        Body h = heavier(b, b);
        Console.WriteLine($"struct: {h.Id} {h.Mass} {h.Shape}");
        var ps = new[] { new Vec3 { X = 1, Y = 2, Z = 3 }, new Vec3 { X = 4, Y = 5, Z = 6 } };
        fixed (Vec3* p = ps) scale_all(new Vec3Arr { Ptr = p, Len = ps.Length }, 0.5f);
        Console.WriteLine($"array: {ps[1].X} {ps[1].Y} {ps[1].Z}");
        int st = Parse("17", out int v);
        Console.WriteLine($"value: {st} {v}");
        st = Parse("oops", out v);
        Console.WriteLine($"error: {st} {Error()}");
        item(new IntArr(), 0);
        Console.WriteLine($"runtime error: {(Error().Contains("\"FDG1001\"") ? "FDG1001" : "none")}");
        int total = 0;
        int r = apply(new FnInt { Fn = &Next, Ctx = &total }, 10);
        Console.WriteLine($"callback: {r} total {total}");
        FnInt a = adder(100);
        Console.WriteLine($"function: {a.Fn(a.Ctx, 1)}");
        Str x = Greet("a");
        geo_keep(); // x stays until geo_thread_end
        Str y = Greet("b");
        Console.WriteLine($"kept: {Text(x)} {Text(y)}");
        long n = 0;
        for (int i = 0; i < 500; i++) {
            n += evens(200000).Len;
            geo_keep();
            geo_thread_end();
        }
        Console.WriteLine($"freed: {n}");
    }
}
