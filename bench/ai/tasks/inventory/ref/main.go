package main

import (
	"bufio"
	"fmt"
	"os"
	"sort"
	"strconv"
	"strings"
)

type change struct {
	item string
	n    int
}

func main() {
	stock := map[string]int{}
	var done []change
	in := bufio.NewScanner(os.Stdin)
	for in.Scan() {
		parts := strings.Fields(in.Text())
		if len(parts) == 0 {
			continue
		}
		switch parts[0] {
		case "report":
			items, units := 0, 0
			for _, n := range stock {
				if n > 0 {
					items++
					units += n
				}
			}
			fmt.Printf("report: %d items, %d units\n", items, units)
			continue
		case "undo":
			if len(done) == 0 {
				fmt.Println("error: nothing to undo")
			} else {
				c := done[len(done)-1]
				done = done[:len(done)-1]
				stock[c.item] -= c.n
			}
			continue
		}
		cmd, item := parts[0], parts[1]
		n, _ := strconv.Atoi(parts[2])
		switch cmd {
		case "add":
			stock[item] += n
			done = append(done, change{item, n})
		case "remove":
			if stock[item] < n {
				fmt.Println("error: not enough " + item)
			} else {
				stock[item] -= n
				done = append(done, change{item, -n})
			}
		}
	}
	names := make([]string, 0, len(stock))
	for k := range stock {
		names = append(names, k)
	}
	sort.Strings(names)
	for _, item := range names {
		if stock[item] > 0 {
			fmt.Println(item, stock[item])
		}
	}
}
