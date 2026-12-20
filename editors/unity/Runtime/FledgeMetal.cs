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

        [DllImport(Library)] static extern IntPtr fdg_metal_preload(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string source, [MarshalAs(UnmanagedType.LPUTF8Str)] string entry,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string directory);
        [DllImport(Library)] static extern int fdg_metal_poll(IntPtr ticket, [Out] byte[] error, int capacity);
        [DllImport(Library)] static extern int fdg_metal_execute(IntPtr ticket, [In, Out] float[] values, int n, int groupSize);
        [DllImport(Library)] static extern void fdg_metal_release(IntPtr ticket);
        [DllImport(Library)] static extern void fdg_metal_drain();

        public enum Preparation { Pending = -1, Failed = 0, Compiled = 1, ArchiveHit = 3 }

        // A preload ticket owns one independent variant. Native code copies the
        // arguments before returning and keeps pending work alive after release.
        public static Ticket Preload(string source, string entry, string directory = null)
        {
            ValidateSource(source, entry);
            if (string.IsNullOrEmpty(directory)) directory = null;
            else if (!directory.StartsWith("/", StringComparison.Ordinal) || directory.Contains("\0"))
                throw new ArgumentException("Supply an absolute cache directory without embedded NUL", nameof(directory));
            IntPtr ticket = fdg_metal_preload(source, entry, directory);
            if (ticket == IntPtr.Zero) throw new InvalidOperationException("Metal preload could not be queued");
            return new Ticket(ticket);
        }

        // Call after disposing all tickets and before unloading the native library.
        public static void Drain() { fdg_metal_drain(); }

        public sealed class Ticket : IDisposable
        {
            readonly object gate = new object();
            readonly byte[] diagnostics = new byte[4096];
            IntPtr ticket;

            internal Ticket(IntPtr ticket) { this.ticket = ticket; }

            public Preparation Poll(out string error)
            {
                lock (gate)
                {
                    if (ticket == IntPtr.Zero) throw new ObjectDisposedException(nameof(Ticket));
                    error = string.Empty;
                    var state = (Preparation)fdg_metal_poll(ticket, diagnostics, diagnostics.Length);
                    switch (state)
                    {
                        case Preparation.Pending:
                        case Preparation.Compiled:
                        case Preparation.ArchiveHit:
                            break;
                        case Preparation.Failed:
                            int end = Array.IndexOf(diagnostics, (byte)0);
                            error = Encoding.UTF8.GetString(diagnostics, 0, end < 0 ? diagnostics.Length : end);
                            if (error.Length == 0) error = "Metal preparation failed";
                            break;
                        default:
                            throw new InvalidOperationException("Unknown Metal preload status " + (int)state);
                    }
                    return state;
                }
            }

            // Never waits for compilation. A successful dispatch waits for GPU
            // readback and updates values in place. Prefer ExecuteAsync in a game.
            public bool TryExecute(float[] values, int groupSize)
            {
                ValidateInput(values, groupSize);
                lock (gate)
                {
                    if (ticket == IntPtr.Zero) throw new ObjectDisposedException(nameof(Ticket));
                    return fdg_metal_execute(ticket, values, values.Length, groupSize) == 1;
                }
            }

            public Task<float[]> ExecuteAsync(float[] input, int groupSize)
            {
                ValidateInput(input, groupSize);
                var values = (float[])input.Clone();
                return Task.Run(() =>
                {
                    var state = Poll(out string error);
                    if (state == Preparation.Pending) throw new InvalidOperationException("Metal preload is still pending");
                    if (state == Preparation.Failed) throw new InvalidOperationException(error);
                    if (!TryExecute(values, groupSize)) throw new InvalidOperationException("Metal dispatch failed");
                    return values;
                });
            }

            public void Dispose()
            {
                lock (gate)
                {
                    if (ticket == IntPtr.Zero) return;
                    fdg_metal_release(ticket);
                    ticket = IntPtr.Zero;
                }
            }
        }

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

        static void ValidateSource(string source, string entry)
        {
            if (string.IsNullOrEmpty(source) || source.Contains("\0") || string.IsNullOrEmpty(entry) || entry.Contains("\0"))
                throw new ArgumentException("Supply source and entry without embedded NUL");
        }

        static void ValidateInput(float[] input, int groupSize)
        {
            if (input == null || input.Length == 0 || groupSize <= 0 || input.Length % groupSize != 0)
                throw new ArgumentException("Supply whole groups of floats");
        }

        public Task<Result> RunAsync(string source, string entry, float[] input, int groupSize)
        {
            ValidateSource(source, entry);
            ValidateInput(input, groupSize);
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
