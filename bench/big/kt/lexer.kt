// Splits a statement into tokens.

enum class Tok {
    NUM,     // digits
    STR,     // 'text'
    IDENT,   // lower case name
    KEYWORD, // a keyword in any case
    SYM,     // punctuation and operators
    BAD,     // anything the grammar never accepts
    END,     // end of the statement
}

class Token(
    var kind: Tok,
    val text: String, // as written
    var word: String, // keyword in upper case, or the contents of a string
    val pos: Int,     // byte offset of the first byte
    val end: Int,     // byte offset after the last byte
) {
    var num = 0L // value of a number
}

private const val MAX_DIGITS = 18

private val KEYWORDS = setOf(
    "SELECT", "FROM", "JOIN", "ON", "WHERE", "GROUP", "BY", "ORDER", "LIMIT",
    "EXPLAIN", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "CREATE",
    "INDEX", "AS", "ASC", "DESC", "AND", "OR", "NOT", "CONTAINS", "STARTS",
    "COUNT", "SUM", "MIN", "MAX", "AVG",
)

fun isKeyword(w: String) = w in KEYWORDS

private fun isDigit(c: Char) = c in '0'..'9'

private fun isLetter(c: Char) = c in 'a'..'z' || c in 'A'..'Z' || c == '_'

private fun isSpace(c: Char) = c == ' ' || c == '\t' || c == '\n' || c == '\r'

private fun tok(kind: Tok, src: String, pos: Int, end: Int): Token {
    val text = src.substring(pos, end)
    return Token(kind, text, text, pos, end)
}

// length of the symbol at i, 0 if there is none
private fun symbolLen(src: String, i: Int): Int {
    val c = src[i]
    val next = if (i + 1 < src.length) src[i + 1] else '\u0000'
    if ((c == '!' || c == '<' || c == '>') && next == '=') {
        return 2
    }
    return when (c) {
        ',', '(', ')', '*', '+', '-', '/', '%', '.', '=', '<', '>', ';' -> 1
        else -> 0
    }
}

// All tokens of src; the last one is always Tok.END.
fun tokenize(src: String): List<Token> {
    val toks = mutableListOf<Token>()
    val n = src.length
    var i = 0
    while (i < n) {
        val c = src[i]
        if (isSpace(c)) {
            i++
            continue
        }
        val start = i
        if (isDigit(c)) {
            while (i < n && isDigit(src[i])) {
                i++
            }
            val t = tok(Tok.NUM, src, start, i)
            if (t.text.length > MAX_DIGITS) {
                t.kind = Tok.BAD
            } else {
                t.num = t.text.toLong()
            }
            toks.add(t)
        } else if (isLetter(c)) {
            while (i < n && (isLetter(src[i]) || isDigit(src[i]))) {
                i++
            }
            val t = tok(Tok.IDENT, src, start, i)
            val up = t.text.uppercase()
            if (isKeyword(up)) {
                t.kind = Tok.KEYWORD
                t.word = up
            } else if (t.text != t.text.lowercase()) {
                t.kind = Tok.BAD
            }
            toks.add(t)
        } else if (c == '\'') {
            i++
            while (i < n && src[i] != '\'') {
                i++
            }
            if (i >= n) {
                toks.add(tok(Tok.BAD, src, start, n))
            } else {
                i++
                val t = tok(Tok.STR, src, start, i)
                t.word = src.substring(start + 1, i - 1)
                toks.add(t)
            }
        } else {
            val k = symbolLen(src, i)
            if (k == 0) {
                i++
                toks.add(tok(Tok.BAD, src, start, i))
            } else {
                i += k
                toks.add(tok(Tok.SYM, src, start, i))
            }
        }
    }
    toks.add(Token(Tok.END, "end", "", n, n))
    return toks
}
