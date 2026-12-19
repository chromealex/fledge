// C++17 task graph: a pool of std::threads, each system split into chunks of 4096 entities; a system's chunks
// become ready when every system it waits for has finished (dependency counters), the frame ends when all
// chunks are done. No library beyond the standard one.
#include <atomic>
#include <condition_variable>
#include <cstdio>
#include <deque>
#include <mutex>
#include <thread>
#include <vector>

static const int N = 100000, SYSTEMS = 64, FRAMES = 200, CHUNK = 4096;
struct Sys { int w, a, b; double k; std::vector<int> after, before; std::atomic<int> wait{0}, left{0}; };

static std::vector<std::vector<double>> cs(16, std::vector<double>(N));
static Sys ss[SYSTEMS];
static std::mutex mu;
static std::condition_variable cv, done_cv;
static std::deque<std::pair<int, int>> q; // system, chunk
static int done = 0, chunks = (N + CHUNK - 1) / CHUNK;
static bool stop = false;

static void ready(int s) { // with mu held
    ss[s].left = chunks;
    for (int c = 0; c < chunks; c++) q.push_back({s, c});
    cv.notify_all();
}

static void work() {
    std::unique_lock<std::mutex> l(mu);
    for (;;) {
        cv.wait(l, [] { return stop || !q.empty(); });
        if (stop) return;
        auto [s, c] = q.front();
        q.pop_front();
        l.unlock();
        Sys &y = ss[s];
        double *w = cs[y.w].data(), *a = cs[y.a].data(), *b = cs[y.b].data();
        int hi = (c + 1) * CHUNK < N ? (c + 1) * CHUNK : N;
        for (int i = c * CHUNK; i < hi; i++) w[i] = w[i] * 0.99 + a[i] * 0.01 * y.k - b[i] * 0.005 + 0.001;
        l.lock();
        if (--y.left == 0) {
            for (int t : y.before) if (--ss[t].wait == 0) ready(t);
            if (++done == SYSTEMS) done_cv.notify_all();
        }
    }
}

int main() {
    for (int c = 0; c < 16; c++)
        for (int i = 0; i < N; i++) cs[c][i] = (double)((i * (c + 1)) % 1000) / 1000.0;
    for (int s = 0; s < SYSTEMS; s++) {
        int w = s % 16, a = (s * 7 + 3) % 16, b = (s * 5 + 11) % 16;
        if (a == w) a = (a + 1) % 16;
        if (b == w) b = (b + 2) % 16;
        ss[s].w = w; ss[s].a = a; ss[s].b = b; ss[s].k = 1.0 + s / 64.0;
        for (int i = 0; i < s; i++) {
            Sys &x = ss[i];
            if (x.w == w || x.w == a || x.w == b || w == x.a || w == x.b) { ss[s].after.push_back(i); x.before.push_back(s); }
        }
    }
    unsigned n = std::thread::hardware_concurrency();
    std::vector<std::thread> pool;
    for (unsigned t = 0; t < n; t++) pool.emplace_back(work);
    for (int f = 0; f < FRAMES; f++) {
        std::unique_lock<std::mutex> l(mu);
        done = 0;
        for (int s = 0; s < SYSTEMS; s++) ss[s].wait = (int)ss[s].after.size();
        for (int s = 0; s < SYSTEMS; s++) if (ss[s].after.empty()) ready(s);
        done_cv.wait(l, [] { return done == SYSTEMS; });
    }
    { std::lock_guard<std::mutex> l(mu); stop = true; }
    cv.notify_all();
    for (auto &t : pool) t.join();
    double total = 0;
    for (auto &c : cs) for (double x : c) total += x;
    printf("%lld\n", (long long)(total * 1000.0));
}
