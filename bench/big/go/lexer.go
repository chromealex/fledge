// Splits a statement into tokens.
package main

import (
	"strconv"
	"strings"
)

type Tok int

const (
	TokNum     Tok = iota // digits
	TokStr                // 'text'
	TokIdent              // lower case name
	TokKeyword            // a keyword in any case
	TokSym                // punctuation and operators
	TokBad                // anything the grammar never accepts
	TokEnd                // end of the statement
)

type Token struct {
	Kind Tok
	Text string // as written
	Word string // keyword in upper case, or the contents of a string
	Num  int64  // value of a number
	Pos  int    // byte offset of the first byte
	End  int    // byte offset after the last byte
}

const maxDigits = 18

func isKeyword(w string) bool {
	switch w {
	case "SELECT", "FROM", "JOIN", "ON", "WHERE", "GROUP", "BY", "ORDER", "LIMIT",
		"EXPLAIN", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "CREATE",
		"INDEX", "AS", "ASC", "DESC", "AND", "OR", "NOT", "CONTAINS", "STARTS",
		"COUNT", "SUM", "MIN", "MAX", "AVG":
		return true
	}
	return false
}

func isDigit(c byte) bool  { return c >= '0' && c <= '9' }
func isLetter(c byte) bool { return c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c == '_' }
func isSpace(c byte) bool  { return c == ' ' || c == '\t' || c == '\n' || c == '\r' }

func tok(kind Tok, src string, pos, end int) Token {
	text := src[pos:end]
	return Token{Kind: kind, Text: text, Word: text, Pos: pos, End: end}
}

// the byte after i, or 0 at the end
func nextByte(src string, i int) byte {
	if i+1 < len(src) {
		return src[i+1]
	}
	return 0
}

// length of the symbol at i, 0 if there is none
func symbolLen(src string, i int) int {
	c := src[i]
	if (c == '!' || c == '<' || c == '>') && nextByte(src, i) == '=' {
		return 2
	}
	switch c {
	case ',', '(', ')', '*', '+', '-', '/', '%', '.', '=', '<', '>', ';':
		return 1
	}
	return 0
}

// Tokenize returns all tokens of src; the last one is always TokEnd.
func Tokenize(src string) []Token {
	var toks []Token
	n := len(src)
	i := 0
	for i < n {
		c := src[i]
		if isSpace(c) {
			i++
			continue
		}
		start := i
		switch {
		case isDigit(c):
			for i < n && isDigit(src[i]) {
				i++
			}
			t := tok(TokNum, src, start, i)
			if len(t.Text) > maxDigits {
				t.Kind = TokBad
			} else {
				t.Num, _ = strconv.ParseInt(t.Text, 10, 64)
			}
			toks = append(toks, t)
		case isLetter(c):
			for i < n && (isLetter(src[i]) || isDigit(src[i])) {
				i++
			}
			t := tok(TokIdent, src, start, i)
			up := strings.ToUpper(t.Text)
			if isKeyword(up) {
				t.Kind = TokKeyword
				t.Word = up
			} else if t.Text != strings.ToLower(t.Text) {
				t.Kind = TokBad
			}
			toks = append(toks, t)
		case c == '\'':
			i++
			for i < n && src[i] != '\'' {
				i++
			}
			if i >= n {
				toks = append(toks, tok(TokBad, src, start, n))
			} else {
				i++
				t := tok(TokStr, src, start, i)
				t.Word = src[start+1 : i-1]
				toks = append(toks, t)
			}
		default:
			k := symbolLen(src, i)
			if k == 0 {
				i++
				toks = append(toks, tok(TokBad, src, start, i))
			} else {
				i += k
				toks = append(toks, tok(TokSym, src, start, i))
			}
		}
	}
	return append(toks, Token{Kind: TokEnd, Text: "end", Pos: n, End: n})
}
