package main

import (
	"bufio"
	"fmt"
	"io"
	"os"
	"sort"
	"strconv"
	"strings"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	text, _ := io.ReadAll(os.Stdin)
	counts := map[string]int{}
	words := strings.FieldsFunc(string(text), func(r rune) bool {
		return !(r >= 'a' && r <= 'z' || r >= 'A' && r <= 'Z')
	})
	for _, w := range words {
		counts[strings.ToLower(w)]++
	}
	keys := make([]string, 0, len(counts))
	for w := range counts {
		keys = append(keys, w)
	}
	sort.Slice(keys, func(i, j int) bool {
		if counts[keys[i]] != counts[keys[j]] {
			return counts[keys[i]] > counts[keys[j]]
		}
		return keys[i] < keys[j]
	})
	out := bufio.NewWriter(os.Stdout)
	defer out.Flush()
	for i := 0; i < n && i < len(keys); i++ {
		fmt.Fprintf(out, "%s %d\n", keys[i], counts[keys[i]])
	}
}
