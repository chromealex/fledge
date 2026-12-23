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
	data, _ := io.ReadAll(os.Stdin)
	var ivs [][2]int64
	for _, line := range strings.Split(string(data), "\n") {
		f := strings.Fields(line)
		if len(f) != 2 {
			continue
		}
		a, _ := strconv.ParseInt(f[0], 10, 64)
		b, _ := strconv.ParseInt(f[1], 10, 64)
		ivs = append(ivs, [2]int64{a, b})
	}
	sort.Slice(ivs, func(i, j int) bool {
		if ivs[i][0] != ivs[j][0] {
			return ivs[i][0] < ivs[j][0]
		}
		return ivs[i][1] < ivs[j][1]
	})
	var merged [][2]int64
	for _, iv := range ivs {
		n := len(merged)
		if n > 0 && iv[0] <= merged[n-1][1] {
			merged[n-1][1] = max(merged[n-1][1], iv[1])
		} else {
			merged = append(merged, iv)
		}
	}
	out := bufio.NewWriter(os.Stdout)
	defer out.Flush()
	var total int64
	for _, m := range merged {
		fmt.Fprintf(out, "%d %d\n", m[0], m[1])
		total += m[1] - m[0]
	}
	fmt.Fprintf(out, "total %d\n", total)
}
