// Splits a statement into tokens.
import java.util.ArrayList;
import java.util.List;
import java.util.Set;

enum Tok {
    NUM,     // digits
    STR,     // 'text'
    IDENT,   // lower case name
    KEYWORD, // a keyword in any case
    SYM,     // punctuation and operators
    BAD,     // anything the grammar never accepts
    END,     // end of the statement
}

final class Token {
    Tok kind;
    String text; // as written
    String word; // keyword in upper case, or the contents of a string
    long num;    // value of a number
    int pos;     // byte offset of the first byte
    int end;     // byte offset after the last byte

    Token(Tok kind, String text, String word, int pos, int end) {
        this.kind = kind;
        this.text = text;
        this.word = word;
        this.pos = pos;
        this.end = end;
    }
}

final class Lexer {
    private Lexer() {}

    private static final int MAX_DIGITS = 18;

    private static final Set<String> KEYWORDS = Set.of(
        "SELECT", "FROM", "JOIN", "ON", "WHERE", "GROUP", "BY", "ORDER", "LIMIT",
        "EXPLAIN", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "CREATE",
        "INDEX", "AS", "ASC", "DESC", "AND", "OR", "NOT", "CONTAINS", "STARTS",
        "COUNT", "SUM", "MIN", "MAX", "AVG");

    static boolean isKeyword(String w) {
        return KEYWORDS.contains(w);
    }

    private static boolean isDigit(char c) {
        return c >= '0' && c <= '9';
    }

    private static boolean isLetter(char c) {
        return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_';
    }

    private static boolean isSpace(char c) {
        return c == ' ' || c == '\t' || c == '\n' || c == '\r';
    }

    private static Token tok(Tok kind, String src, int pos, int end) {
        String text = src.substring(pos, end);
        return new Token(kind, text, text, pos, end);
    }

    // length of the symbol at i, 0 if there is none
    private static int symbolLen(String src, int i) {
        char c = src.charAt(i);
        char next = i + 1 < src.length() ? src.charAt(i + 1) : '\0';
        if ((c == '!' || c == '<' || c == '>') && next == '=') {
            return 2;
        }
        return switch (c) {
            case ',', '(', ')', '*', '+', '-', '/', '%', '.', '=', '<', '>', ';' -> 1;
            default -> 0;
        };
    }

    // All tokens of src; the last one is always Tok.END.
    static List<Token> tokenize(String src) {
        List<Token> toks = new ArrayList<>();
        int n = src.length();
        int i = 0;
        while (i < n) {
            char c = src.charAt(i);
            if (isSpace(c)) {
                i++;
                continue;
            }
            int start = i;
            if (isDigit(c)) {
                while (i < n && isDigit(src.charAt(i))) {
                    i++;
                }
                Token t = tok(Tok.NUM, src, start, i);
                if (t.text.length() > MAX_DIGITS) {
                    t.kind = Tok.BAD;
                } else {
                    t.num = Long.parseLong(t.text);
                }
                toks.add(t);
            } else if (isLetter(c)) {
                while (i < n && (isLetter(src.charAt(i)) || isDigit(src.charAt(i)))) {
                    i++;
                }
                Token t = tok(Tok.IDENT, src, start, i);
                String up = t.text.toUpperCase(java.util.Locale.ROOT);
                if (isKeyword(up)) {
                    t.kind = Tok.KEYWORD;
                    t.word = up;
                } else if (!t.text.equals(t.text.toLowerCase(java.util.Locale.ROOT))) {
                    t.kind = Tok.BAD;
                }
                toks.add(t);
            } else if (c == '\'') {
                i++;
                while (i < n && src.charAt(i) != '\'') {
                    i++;
                }
                if (i >= n) {
                    toks.add(tok(Tok.BAD, src, start, n));
                } else {
                    i++;
                    Token t = tok(Tok.STR, src, start, i);
                    t.word = src.substring(start + 1, i - 1);
                    toks.add(t);
                }
            } else {
                int k = symbolLen(src, i);
                if (k == 0) {
                    i++;
                    toks.add(tok(Tok.BAD, src, start, i));
                } else {
                    i += k;
                    toks.add(tok(Tok.SYM, src, start, i));
                }
            }
        }
        toks.add(new Token(Tok.END, "end", "", n, n));
        return toks;
    }
}
