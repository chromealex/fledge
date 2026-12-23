#include <iostream>
#include <string>
#include <vector>

int main() {
    std::ios::sync_with_stdio(false);
    int w, h;
    std::cin >> w >> h;
    std::vector<std::string> g(h);
    for (auto& row : g) std::cin >> row;
    std::vector<int> dist(w * h, -1), q;
    q.reserve(w * h);
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++)
            if (g[y][x] == 'S') {
                dist[y * w + x] = 0;
                q.push_back(y * w + x);
            }
    int answer = -1;
    const int dx[] = {1, -1, 0, 0}, dy[] = {0, 0, 1, -1};
    for (size_t head = 0; head < q.size(); head++) {
        int c = q[head], x = c % w, y = c / w;
        if (g[y][x] == 'E') {
            answer = dist[c];
            break;
        }
        for (int k = 0; k < 4; k++) {
            int nx = x + dx[k], ny = y + dy[k];
            if (nx >= 0 && nx < w && ny >= 0 && ny < h && g[ny][nx] != '#' && dist[ny * w + nx] < 0) {
                dist[ny * w + nx] = dist[c] + 1;
                q.push_back(ny * w + nx);
            }
        }
    }
    std::cout << answer << '\n';
}
