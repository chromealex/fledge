package main

import (
	"fmt"
	"io"
	"os"
	"strconv"
	"strings"
)

func main() {
	data, _ := io.ReadAll(os.Stdin)
	lines := strings.Split(string(data), "\n")
	f := strings.Fields(lines[0])
	w, _ := strconv.Atoi(f[0])
	h, _ := strconv.Atoi(f[1])
	g := lines[1 : 1+h]
	dist := make([]int, w*h)
	for i := range dist {
		dist[i] = -1
	}
	var q []int
	for y := 0; y < h; y++ {
		for x := 0; x < w; x++ {
			if g[y][x] == 'S' {
				dist[y*w+x] = 0
				q = append(q, y*w+x)
			}
		}
	}
	answer := -1
	dx := []int{1, -1, 0, 0}
	dy := []int{0, 0, 1, -1}
	for head := 0; head < len(q); head++ {
		c := q[head]
		x, y := c%w, c/w
		if g[y][x] == 'E' {
			answer = dist[c]
			break
		}
		for k := 0; k < 4; k++ {
			nx, ny := x+dx[k], y+dy[k]
			if nx >= 0 && nx < w && ny >= 0 && ny < h && g[ny][nx] != '#' && dist[ny*w+nx] < 0 {
				dist[ny*w+nx] = dist[c] + 1
				q = append(q, ny*w+nx)
			}
		}
	}
	fmt.Println(answer)
}
