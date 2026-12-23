package main

import (
	"fmt"
	"io"
	"os"
	"strconv"
	"strings"
)

func justify(words []string, width int) string {
	lines := [][]string{{}}
	size := 0
	for _, w := range words {
		if len(lines[len(lines)-1]) > 0 && size+1+len(w) > width {
			lines = append(lines, []string{})
			size = 0
		}
		last := len(lines) - 1
		if len(lines[last]) > 0 {
			size++
		}
		size += len(w)
		lines[last] = append(lines[last], w)
	}
	var out []string
	for i, l := range lines {
		if i == len(lines)-1 || len(l) == 1 {
			out = append(out, strings.Join(l, " "))
			continue
		}
		gaps := len(l) - 1
		spaces := width
		for _, w := range l {
			spaces -= len(w)
		}
		var b strings.Builder
		for j := 0; j < gaps; j++ {
			n := spaces / gaps
			if j < spaces%gaps {
				n++
			}
			b.WriteString(l[j])
			b.WriteString(strings.Repeat(" ", n))
		}
		b.WriteString(l[gaps])
		out = append(out, b.String())
	}
	return strings.Join(out, "\n")
}

func main() {
	width, _ := strconv.Atoi(os.Args[1])
	data, _ := io.ReadAll(os.Stdin)
	var paras []string
	var cur []string
	for _, line := range strings.Split(string(data), "\n") {
		ws := strings.FieldsFunc(line, func(r rune) bool { return r == ' ' || r == '\t' || r == '\r' })
		if len(ws) > 0 {
			cur = append(cur, ws...)
		} else if len(cur) > 0 {
			paras = append(paras, justify(cur, width))
			cur = nil
		}
	}
	if len(cur) > 0 {
		paras = append(paras, justify(cur, width))
	}
	if len(paras) > 0 {
		fmt.Println(strings.Join(paras, "\n\n"))
	}
}
