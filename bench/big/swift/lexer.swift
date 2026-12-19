// Splits a statement into tokens.

enum Tok {
    case num     // digits
    case str     // 'text'
    case ident   // lower case name
    case keyword // a keyword in any case
    case sym     // punctuation and operators
    case bad     // anything the grammar never accepts
    case end     // end of the statement
}

struct Token {
    var kind: Tok
    var text: String // as written
    var word: String // keyword in upper case, or the contents of a string
    var num = 0      // value of a number
    var pos: Int     // byte offset of the first byte
    var end: Int     // byte offset after the last byte
}

let maxDigits = 18

let keywords: Set<String> = [
    "SELECT", "FROM", "JOIN", "ON", "WHERE", "GROUP", "BY", "ORDER", "LIMIT",
    "EXPLAIN", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "CREATE",
    "INDEX", "AS", "ASC", "DESC", "AND", "OR", "NOT", "CONTAINS", "STARTS",
    "COUNT", "SUM", "MIN", "MAX", "AVG",
]

private func isDigit(_ c: UInt8) -> Bool { c >= UInt8(ascii: "0") && c <= UInt8(ascii: "9") }

private func isLetter(_ c: UInt8) -> Bool {
    (c >= UInt8(ascii: "a") && c <= UInt8(ascii: "z")) || (c >= UInt8(ascii: "A") && c <= UInt8(ascii: "Z"))
        || c == UInt8(ascii: "_")
}

private func isSpace(_ c: UInt8) -> Bool {
    c == UInt8(ascii: " ") || c == UInt8(ascii: "\t") || c == UInt8(ascii: "\n") || c == UInt8(ascii: "\r")
}

// the text of the bytes pos..<end
func slice(_ b: [UInt8], _ pos: Int, _ end: Int) -> String {
    String(decoding: b[pos..<end], as: UTF8.self)
}

private func tok(_ kind: Tok, _ b: [UInt8], _ pos: Int, _ end: Int) -> Token {
    let text = slice(b, pos, end)
    return Token(kind: kind, text: text, word: text, pos: pos, end: end)
}

// length of the symbol at i, 0 if there is none
private func symbolLen(_ b: [UInt8], _ i: Int) -> Int {
    let c = b[i]
    let next = i + 1 < b.count ? b[i + 1] : 0
    if (c == UInt8(ascii: "!") || c == UInt8(ascii: "<") || c == UInt8(ascii: ">")) && next == UInt8(ascii: "=") {
        return 2
    }
    switch c {
    case UInt8(ascii: ","), UInt8(ascii: "("), UInt8(ascii: ")"), UInt8(ascii: "*"), UInt8(ascii: "+"),
        UInt8(ascii: "-"), UInt8(ascii: "/"), UInt8(ascii: "%"), UInt8(ascii: "."), UInt8(ascii: "="),
        UInt8(ascii: "<"), UInt8(ascii: ">"), UInt8(ascii: ";"):
        return 1
    default:
        return 0
    }
}

// All tokens of src; the last one is always .end.
func tokenize(_ src: String) -> [Token] {
    let b = Array(src.utf8)
    var toks: [Token] = []
    let n = b.count
    var i = 0
    while i < n {
        let c = b[i]
        if isSpace(c) {
            i += 1
            continue
        }
        let start = i
        if isDigit(c) {
            while i < n && isDigit(b[i]) {
                i += 1
            }
            var t = tok(.num, b, start, i)
            if t.text.utf8.count > maxDigits {
                t.kind = .bad
            } else {
                t.num = Int(t.text)!
            }
            toks.append(t)
        } else if isLetter(c) {
            while i < n && (isLetter(b[i]) || isDigit(b[i])) {
                i += 1
            }
            var t = tok(.ident, b, start, i)
            let up = t.text.uppercased()
            if keywords.contains(up) {
                t.kind = .keyword
                t.word = up
            } else if t.text != t.text.lowercased() {
                t.kind = .bad
            }
            toks.append(t)
        } else if c == UInt8(ascii: "'") {
            i += 1
            while i < n && b[i] != UInt8(ascii: "'") {
                i += 1
            }
            if i >= n {
                toks.append(tok(.bad, b, start, n))
            } else {
                i += 1
                var t = tok(.str, b, start, i)
                t.word = slice(b, start + 1, i - 1)
                toks.append(t)
            }
        } else {
            let k = symbolLen(b, i)
            if k == 0 {
                i += 1
                toks.append(tok(.bad, b, start, i))
            } else {
                i += k
                toks.append(tok(.sym, b, start, i))
            }
        }
    }
    toks.append(Token(kind: .end, text: "end", word: "", pos: n, end: n))
    return toks
}
