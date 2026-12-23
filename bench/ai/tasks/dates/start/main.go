package main

import (
	"bufio"
	"fmt"
	"os"
	"strconv"
	"strings"
)

var months = []int{31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31}

func leap(y int) bool {
	return y%4 == 0
}

func days(date string) int {
	p := strings.Split(date, "-")
	y, _ := strconv.Atoi(p[0])
	m, _ := strconv.Atoi(p[1])
	d, _ := strconv.Atoi(p[2])
	n := 0
	for year := 1; year < y; year++ {
		if leap(year) {
			n += 366
		} else {
			n += 365
		}
	}
	for month := 1; month < m; month++ {
		n += months[month-1]
		if month == 2 && leap(y) {
			n++
		}
	}
	return n + d - 1
}

func abs(x int) int {
	if x < 0 {
		return -x
	}
	return x
}

func main() {
	in := bufio.NewScanner(os.Stdin)
	for in.Scan() {
		line := strings.TrimSpace(in.Text())
		if line == "" {
			continue
		}
		ds := strings.Fields(line)
		fmt.Println(abs(days(ds[1]) - days(ds[0])))
	}
}
