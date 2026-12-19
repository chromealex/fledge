// Sums a group over 5xx lines (regexp).
package main

import (
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
)

func main() {
	text, err := os.ReadFile(filepath.Join(os.Args[1], "log.txt"))
	if err != nil {
		panic(err)
	}
	re := regexp.MustCompile(`status=5\d\d took=(\d+)ms`)
	var count, total int64
	for _, m := range re.FindAllSubmatch(text, -1) {
		n, _ := strconv.ParseInt(string(m[1]), 10, 64)
		count++
		total += n
	}
	fmt.Println(count, total)
}
