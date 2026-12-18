// Splits a statement into tokens.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tok {
    Num,     // digits
    Str,     // 'text'
    Ident,   // lower case name
    Keyword, // a keyword in any case
    Sym,     // punctuation and operators
    Bad,     // anything the grammar never accepts
    End,     // end of the statement
}

#[derive(Clone)]
pub struct Token {
    pub kind: Tok,
    pub text: String, // as written
    pub word: String, // keyword in upper case, or the contents of a string
    pub num: i64,     // value of a number
    pub pos: usize,   // byte offset of the first byte
    pub end: usize,   // byte offset after the last byte
}

const MAX_DIGITS: usize = 18;

pub fn is_keyword(w: &str) -> bool {
    matches!(w,
        "SELECT" | "FROM" | "JOIN" | "ON" | "WHERE" | "GROUP" | "BY" | "ORDER" | "LIMIT"
        | "EXPLAIN" | "INSERT" | "INTO" | "VALUES" | "UPDATE" | "SET" | "DELETE" | "CREATE"
        | "INDEX" | "AS" | "ASC" | "DESC" | "AND" | "OR" | "NOT" | "CONTAINS" | "STARTS"
        | "COUNT" | "SUM" | "MIN" | "MAX" | "AVG")
}

fn is_digit(c: u8) -> bool {
    c.is_ascii_digit()
}

fn is_letter(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_space(c: u8) -> bool {
    c == b' ' || c == b'\t' || c == b'\n' || c == b'\r'
}

fn tok(kind: Tok, src: &str, pos: usize, end: usize) -> Token {
    let text = src[pos..end].to_string();
    Token { kind, word: text.clone(), text, num: 0, pos, end }
}

// length of the symbol at i, 0 if there is none
fn symbol_len(src: &[u8], i: usize) -> usize {
    let c = src[i];
    let next = next_byte(src, i);
    if (c == b'!' || c == b'<' || c == b'>') && next == b'=' {
        return 2;
    }
    match c {
        b',' | b'(' | b')' | b'*' | b'+' | b'-' | b'/' | b'%' | b'.' | b'=' | b'<' | b'>' | b';' => 1,
        _ => 0,
    }
}

// the byte after i, or 0 at the end
fn next_byte(src: &[u8], i: usize) -> u8 {
    if i + 1 < src.len() {
        return src[i + 1];
    }
    0
}

// All tokens of src; the last one is always Tok::End.
pub fn tokenize(src: &str) -> Vec<Token> {
    let b = src.as_bytes();
    let mut toks = Vec::new();
    let n = b.len();
    let mut i = 0;
    while i < n {
        let c = b[i];
        if is_space(c) {
            i += 1;
            continue;
        }
        let start = i;
        if is_digit(c) {
            while i < n && is_digit(b[i]) {
                i += 1;
            }
            let mut t = tok(Tok::Num, src, start, i);
            if t.text.len() > MAX_DIGITS {
                t.kind = Tok::Bad;
            } else {
                t.num = t.text.parse().unwrap();
            }
            toks.push(t);
        } else if is_letter(c) {
            while i < n && (is_letter(b[i]) || is_digit(b[i])) {
                i += 1;
            }
            let mut t = tok(Tok::Ident, src, start, i);
            let up = t.text.to_ascii_uppercase();
            if is_keyword(&up) {
                t.kind = Tok::Keyword;
                t.word = up;
            } else if t.text != t.text.to_ascii_lowercase() {
                t.kind = Tok::Bad;
            }
            toks.push(t);
        } else if c == b'\'' {
            i += 1;
            while i < n && b[i] != b'\'' {
                i += 1;
            }
            if i >= n {
                toks.push(tok(Tok::Bad, src, start, n));
            } else {
                i += 1;
                let mut t = tok(Tok::Str, src, start, i);
                t.word = src[start + 1..i - 1].to_string();
                toks.push(t);
            }
        } else {
            let k = symbol_len(b, i);
            if k == 0 {
                i += 1;
                toks.push(tok(Tok::Bad, src, start, i));
            } else {
                i += k;
                toks.push(tok(Tok::Sym, src, start, i));
            }
        }
    }
    toks.push(Token { kind: Tok::End, text: "end".to_string(), word: String::new(), num: 0, pos: n, end: n });
    toks
}

#[cfg(test)]
mod tests {
    use super::*;

    // the kinds of all tokens as one line
    fn kinds(src: &str) -> String {
        tokenize(src).iter().map(|t| format!("{:?}", t.kind)).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn tokens_of_a_select() {
        let toks = tokenize("Select name, price*2 FROM products WHERE name <= 'Ka lo'");
        assert_eq!(toks.len(), 13);
        assert!(toks[0].kind == Tok::Keyword && toks[0].word == "SELECT");
        assert!(toks[1].kind == Tok::Ident && toks[1].text == "name");
        assert!(toks[3].text == "price" && toks[4].text == "*" && toks[5].num == 2);
        assert!(toks[10].text == "<=" && toks[10].pos == 46);
        assert!(toks[11].kind == Tok::Str && toks[11].word == "Ka lo");
        assert!(toks[12].kind == Tok::End && toks[12].pos == 56);
    }

    #[test]
    fn bad_tokens() {
        assert_eq!(kinds("a ! b"), "Ident Bad Ident End");
        assert_eq!(kinds("a != b"), "Ident Sym Ident End");
        assert_eq!(kinds("Orders"), "Bad End");
        assert_eq!(kinds("'open"), "Bad End");
        assert_eq!(kinds("x1 >= 10;"), "Ident Sym Num Sym End");
    }
}
