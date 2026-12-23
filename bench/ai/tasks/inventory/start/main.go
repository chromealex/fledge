package main

import (
	"bufio"
	"fmt"
	"os"
	"sort"
	"strconv"
	"strings"
)

func main() {
	stock := map[string]int{}
	in := bufio.NewScanner(os.Stdin)
	for in.Scan() {
		parts := strings.Fields(in.Text())
		if len(parts) == 0 {
			continue
		}
		cmd, item := parts[0], parts[1]
		n, _ := strconv.Atoi(parts[2])
		switch cmd {
		case "add":
			stock[item] += n
		case "remove":
			if stock[item] < n {
				fmt.Println("error: not enough " + item)
			} else {
				stock[item] -= n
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
