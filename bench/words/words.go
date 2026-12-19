package main

import (
	"bufio"
	"cmp"
	"fmt"
	"os"
	"slices"
	"strings"
)

func word(n int32) string {
	var s []byte
	for {
		s = append(s, byte('a'+n%26))
		n /= 26
		if n == 0 {
			return string(s)
		}
	}
}

func main() {
	var words []string
	x := int64(42)
	for i := 0; i < 3_000_000; i++ {
		x = (x*1103515245 + 12345) % 2147483648
		words = append(words, word(int32((x/64%300)*(x/65536%300))))
	}
	text := strings.Join(words, " ")

	counts := map[string]int32{}
	for _, w := range strings.Split(text, " ") {
		counts[w]++
	}
	type entry struct {
		w string
		n int32
	}
	top := make([]entry, 0, len(counts))
	for w, n := range counts {
		top = append(top, entry{w, n})
	}
	slices.SortFunc(top, func(a, b entry) int {
		return cmp.Or(cmp.Compare(b.n, a.n), cmp.Compare(a.w, b.w))
	})
	out := bufio.NewWriter(os.Stdout)
	defer out.Flush()
	fmt.Fprintln(out, len(top))
	for _, e := range top[:10] {
		fmt.Fprintln(out, e.w, e.n)
	}
}
