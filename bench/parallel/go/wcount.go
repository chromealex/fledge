// wcount: the file is cut into THREADS parts at whitespace; a goroutine per part counts its words in its own
// map[string]*int (a lookup with string(bytes) does not allocate; only a new word does), merged at the end.
package main

import (
	"fmt"
	"os"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"sync"
)

func threads() int {
	if t, err := strconv.Atoi(os.Getenv("THREADS")); err == nil && t > 0 {
		return t
	}
	return 28
}

func space(c byte) bool {
	return c == ' ' || c == '\n' || c == '\t' || c == '\r' || c == '\v' || c == '\f'
}

func count(data []byte) map[string]*int {
	m := make(map[string]*int)
	for i := 0; i < len(data); {
		for i < len(data) && space(data[i]) {
			i++
		}
		j := i
		for j < len(data) && !space(data[j]) {
			j++
		}
		if j > i {
			w := data[i:j]
			if c := m[string(w)]; c != nil {
				*c++
			} else {
				one := 1
				m[string(w)] = &one
			}
		}
		i = j
	}
	return m
}

func main() {
	data, err := os.ReadFile(os.Args[1])
	if err != nil {
		panic(err)
	}
	t := threads()
	runtime.GOMAXPROCS(t)
	// part boundaries moved forward to the next whitespace
	cuts := make([]int, t+1)
	cuts[t] = len(data)
	for k := 1; k < t; k++ {
		c := max(len(data)*k/t, cuts[k-1])
		for c < len(data) && !space(data[c]) {
			c++
		}
		cuts[k] = c
	}
	maps := make([]map[string]*int, t)
	var wg sync.WaitGroup
	for k := range t {
		wg.Add(1)
		go func() { defer wg.Done(); maps[k] = count(data[cuts[k]:cuts[k+1]]) }()
	}
	wg.Wait()
	all := make(map[string]int, len(maps[0]))
	for _, m := range maps {
		for w, c := range m {
			all[w] += *c
		}
	}
	type wc struct {
		w string
		c int
	}
	list := make([]wc, 0, len(all))
	total := 0
	for w, c := range all {
		list = append(list, wc{w, c})
		total += c
	}
	slices.SortFunc(list, func(a, b wc) int {
		if a.c != b.c {
			return b.c - a.c
		}
		return strings.Compare(a.w, b.w)
	})
	fmt.Printf("words %d distinct %d\n", total, len(all))
	for _, e := range list[:min(10, len(list))] {
		fmt.Println(e.w, e.c)
	}
}
