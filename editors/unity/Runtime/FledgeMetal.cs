#if UNITY_EDITOR_OSX || UNITY_STANDALONE_OSX
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading.Tasks;

namespace Fledge.Shaders
{
    // One cached compute pipeline per instance. No calls into Unity from the worker.
    public sealed class FledgeMetal : IDisposable
    {
        const string Library = "FledgeMetal";
        [DllImport(Library)] static extern IntPtr fdg_metal_create();
        [DllImport(Library)] static extern void fdg_metal_free(IntPtr context);
        [DllImport(Library)] static extern int fdg_metal_prepare(IntPtr context,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string source, [MarshalAs(UnmanagedType.LPUTF8Str)] string entry,
            [Out] byte[] error, int capacity);
        [DllImport(Library)] static extern int fdg_metal_run(IntPtr context, [In, Out] float[] values, int n, int groupSize);

        readonly object gate = new object();
        IntPtr context;

        public FledgeMetal()
        {
            context = fdg_metal_create();
            if (context == IntPtr.Zero) throw new InvalidOperationException("No Metal command queue");
        }

        public sealed class Result
        {
            public readonly float[] Values;
            public readonly bool Reused;
            internal Result(float[] values, bool reused) { Values = values; Reused = reused; }
        }

        public Task<Result> RunAsync(string source, string entry, float[] input, int groupSize)
        {
            if (string.IsNullOrEmpty(source) || source.Contains("\0") || string.IsNullOrEmpty(entry) || entry.Contains("\0"))
                throw new ArgumentException("Supply source and entry without embedded NUL");
            if (input == null || input.Length == 0 || groupSize <= 0 || input.Length % groupSize != 0)
                throw new ArgumentException("Supply whole groups of floats");
            var values = (float[])input.Clone();
            return Task.Run(() =>
            {
                lock (gate)
                {
                    if (context == IntPtr.Zero) throw new ObjectDisposedException(nameof(FledgeMetal));
                    var error = new byte[4096];
                    int state = fdg_metal_prepare(context, source, entry, error, error.Length);
                    if (state == 0) throw new InvalidOperationException(Encoding.UTF8.GetString(error).TrimEnd('\0'));
                    if (fdg_metal_run(context, values, values.Length, groupSize) == 0)
                        throw new InvalidOperationException("Metal dispatch failed");
                    return new Result(values, state == 2);
                }
            });
        }

        public void Dispose()
        {
            lock (gate)
            {
                fdg_metal_free(context);
                context = IntPtr.Zero;
            }
        }
    }
}
#endif
