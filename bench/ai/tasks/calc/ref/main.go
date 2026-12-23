package main

import (
	"bufio"
	"errors"
	"fmt"
	"io"
	"os"
	"strconv"
	"strings"
)

type tok struct {
	op  byte // 0 for a number
	num int64
}

var errBad = errors.New("bad")

func tokens(line string) ([]tok, error) {
	var ts []tok
	for i := 0; i < len(line); {
		c := line[i]
		switch {
		case c == ' ' || c == '\t':
			i++
		case c >= '0' && c <= '9':
			s := i
			for i < len(line) && line[i] >= '0' && line[i] <= '9' {
				i++
			}
			if i-s > 12 {
				return nil, errBad
			}
			n, _ := strconv.ParseInt(line[s:i], 10, 64)
			ts = append(ts, tok{num: n})
		case strings.IndexByte("+-*/()", c) >= 0:
			ts = append(ts, tok{op: c})
			i++
		default:
			return nil, errBad
		}
	}
	return ts, nil
}

type parser struct {
	ts  []tok
	pos int
}

func (p *parser) peek() byte {
	if p.pos < len(p.ts) {
		if p.ts[p.pos].op == 0 {
			return 'n'
		}
		return p.ts[p.pos].op
	}
	return 0
}

func (p *parser) expr() (int64, error) {
	v, err := p.term()
	if err != nil {
		return 0, err
	}
	for p.peek() == '+' || p.peek() == '-' {
		op := p.peek()
		p.pos++
		w, err := p.term()
		if err != nil {
			return 0, err
		}
		if op == '+' {
			v += w
		} else {
			v -= w
		}
	}
	return v, nil
}

func (p *parser) term() (int64, error) {
	v, err := p.unary()
	if err != nil {
		return 0, err
	}
	for p.peek() == '*' || p.peek() == '/' {
		op := p.peek()
		p.pos++
		w, err := p.unary()
		if err != nil {
			return 0, err
		}
		if op == '*' {
			v *= w
		} else if w == 0 {
			return 0, errBad
		} else {
			v /= w
		}
	}
	return v, nil
}

func (p *parser) unary() (int64, error) {
	switch p.peek() {
	case '-':
		p.pos++
		v, err := p.unary()
		return -v, err
	case '(':
		p.pos++
		v, err := p.expr()
		if err != nil {
			return 0, err
		}
		if p.peek() != ')' {
			return 0, errBad
		}
		p.pos++
		return v, nil
	case 'n':
		p.pos++
		return p.ts[p.pos-1].num, nil
	}
	return 0, errBad
}

func eval(line string) (int64, error) {
	ts, err := tokens(line)
	if err != nil {
		return 0, err
	}
	p := &parser{ts: ts}
	v, err := p.expr()
	if err == nil && p.pos != len(ts) {
		err = errBad
	}
	return v, err
}

func main() {
	text, _ := io.ReadAll(os.Stdin)
	out := bufio.NewWriter(os.Stdout)
	defer out.Flush()
	for _, line := range strings.Split(string(text), "\n") {
		if strings.Trim(line, " \t") == "" {
			continue
		}
		if v, err := eval(line); err != nil {
			fmt.Fprintln(out, "error")
		} else {
			fmt.Fprintln(out, v)
		}
	}
}
