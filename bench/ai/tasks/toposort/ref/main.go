package main

import (
	"container/heap"
	"fmt"
	"io"
	"os"
	"strings"
)

type names []string

func (h names) Len() int           { return len(h) }
func (h names) Less(i, j int) bool { return h[i] < h[j] }
func (h names) Swap(i, j int)      { h[i], h[j] = h[j], h[i] }
func (h *names) Push(x any)        { *h = append(*h, x.(string)) }
func (h *names) Pop() any {
	old := *h
	x := old[len(old)-1]
	*h = old[:len(old)-1]
	return x
}

func main() {
	data, _ := io.ReadAll(os.Stdin)
	deps := map[string]map[string]bool{}
	for _, line := range strings.Split(string(data), "\n") {
		if strings.TrimSpace(line) == "" {
			continue
		}
		name, rest, _ := strings.Cut(line, ":")
		name = strings.TrimSpace(name)
		if deps[name] == nil {
			deps[name] = map[string]bool{}
		}
		for _, d := range strings.Fields(rest) {
			if deps[d] == nil {
				deps[d] = map[string]bool{}
			}
			deps[name][d] = true
		}
	}
	users := map[string][]string{}
	waiting := map[string]int{}
	ready := &names{}
	for n, ds := range deps {
		waiting[n] = len(ds)
		for d := range ds {
			users[d] = append(users[d], n)
		}
		if len(ds) == 0 {
			heap.Push(ready, n)
		}
	}
	var order []string
	for ready.Len() > 0 {
		n := heap.Pop(ready).(string)
		order = append(order, n)
		for _, u := range users[n] {
			waiting[u]--
			if waiting[u] == 0 {
				heap.Push(ready, u)
			}
		}
	}
	if len(order) != len(deps) {
		fmt.Println("cycle")
	} else if len(order) > 0 {
		fmt.Println(strings.Join(order, "\n"))
	}
}
