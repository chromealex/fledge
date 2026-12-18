/* Maze solver: reads a grid, finds the shortest path with BFS, marks it, and counts reachable cells. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MAXW 32
#define MAXH 16

typedef struct {
    int x, y;
} Point;

typedef struct {
    char cells[MAXH][MAXW + 1];
    int w, h;
    Point start, goal;
} Maze;

static const char *ROWS[] = {
    "##########",
    "#S..#....#",
    "#.#.#.##.#",
    "#.#...#..#",
    "#.####.#.#",
    "#......#G#",
    "##########",
};

static int load(Maze *m) {
    m->h = (int)(sizeof(ROWS) / sizeof(ROWS[0]));
    m->w = (int)strlen(ROWS[0]);
    int found = 0;
    for (int y = 0; y < m->h; y++) {
        if ((int)strlen(ROWS[y]) != m->w) return -1;
        strcpy(m->cells[y], ROWS[y]);
        for (int x = 0; x < m->w; x++) {
            if (ROWS[y][x] == 'S') { m->start = (Point){x, y}; found |= 1; }
            if (ROWS[y][x] == 'G') { m->goal = (Point){x, y}; found |= 2; }
        }
    }
    return found == 3 ? 0 : -2;
}

static const int DX[4] = {1, 0, -1, 0};
static const int DY[4] = {0, 1, 0, -1};

/* returns path length or -1; fills prev with the index of the previous cell */
static int bfs(const Maze *m, int *prev, int *reached) {
    int n = m->w * m->h;
    int *dist = malloc(sizeof(int) * n);
    Point *queue = malloc(sizeof(Point) * n);
    for (int i = 0; i < n; i++) { dist[i] = -1; prev[i] = -1; }
    int head = 0, tail = 0;
    queue[tail++] = m->start;
    dist[m->start.y * m->w + m->start.x] = 0;
    *reached = 1;
    while (head < tail) {
        Point p = queue[head++];
        for (int d = 0; d < 4; d++) {
            int nx = p.x + DX[d], ny = p.y + DY[d];
            if (nx < 0 || ny < 0 || nx >= m->w || ny >= m->h) continue;
            if (m->cells[ny][nx] == '#') continue;
            int k = ny * m->w + nx;
            if (dist[k] != -1) continue;
            dist[k] = dist[p.y * m->w + p.x] + 1;
            prev[k] = p.y * m->w + p.x;
            queue[tail++] = (Point){nx, ny};
            (*reached)++;
        }
    }
    int result = dist[m->goal.y * m->w + m->goal.x];
    free(dist);
    free(queue);
    return result;
}

int main(void) {
    Maze m;
    int err = load(&m);
    if (err != 0) {
        fprintf(stderr, "bad maze: %d\n", err);
        return 1;
    }
    printf("maze %dx%d, start (%d,%d), goal (%d,%d)\n", m.w, m.h, m.start.x, m.start.y, m.goal.x, m.goal.y);
    int prev[MAXW * MAXH];
    int reached = 0;
    int len = bfs(&m, prev, &reached);
    if (len < 0) {
        printf("no path\n");
        return 0;
    }
    int turns = 0, lastdir = -1;
    for (int k = prev[m.goal.y * m.w + m.goal.x]; k != -1 && prev[k] != -1; k = prev[k]) {
        m.cells[k / m.w][k % m.w] = '*';
    }
    for (int k = m.goal.y * m.w + m.goal.x; prev[k] != -1; k = prev[k]) {
        int dir = k - prev[k];
        if (lastdir != -1 && dir != lastdir) turns++;
        lastdir = dir;
    }
    for (int y = 0; y < m.h; y++) printf("%s\n", m.cells[y]);
    int open = 0;
    for (int y = 0; y < m.h; y++)
        for (int x = 0; x < m.w; x++)
            if (m.cells[y][x] != '#') open++;
    printf("path %d steps, %d turns, reached %d of %d open cells\n", len, turns, reached, open);
    return 0;
}
