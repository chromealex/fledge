package main

import (
	"fmt"
	"strconv"
	"strings"
)

func main() {
	var csv strings.Builder
	x := int64(42)
	for i := 0; i < 1_000_000; i++ {
		x = (x*1103515245 + 12345) % 2147483648
		fmt.Fprintf(&csv, "%d,item%d,%d\n", i, x%5000, x/5000%1000)
	}
	text := csv.String()
	fmt.Println(len(text))

	total := int32(0)
	var out []string
	for _, line := range strings.Split(strings.TrimSpace(text), "\n") {
		cells := strings.Split(line, ",")
		price, err := strconv.Atoi(cells[2])
		if err != nil {
			panic(err)
		}
		if price >= 100 {
			total += int32(price)
			out = append(out, strings.ToUpper(cells[1])+"="+cells[2])
		}
	}
	result := strings.Join(out, ";")
	fmt.Println(total)
	fmt.Println(len(result))
	fmt.Println(result[:60])
}
