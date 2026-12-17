#include "lexer.hpp"

namespace lexer {

namespace {

bool is_digit(int c) {
    return c >= '0' && c <= '9';
}

bool is_letter(int c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_';
}

bool is_space(int c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r';
}

std::string upper(std::string s) {
    for (char& c : s) {
        if (c >= 'a' && c <= 'z') {
            c = static_cast<char>(c - 'a' + 'A');
        }
    }
    return s;
}

std::string lower(std::string s) {
    for (char& c : s) {
        if (c >= 'A' && c <= 'Z') {
            c = static_cast<char>(c - 'A' + 'a');
        }
    }
    return s;
}

Token tok(Tok kind, const std::string& src, int pos, int end) {
    std::string text = src.substr(pos, end - pos);
    return Token{kind, text, text, 0, pos, end};
}

// the byte after i, or 0 at the end
int next_byte(const std::string& src, int i) {
    if (i + 1 < static_cast<int>(src.size())) {
        return src[i + 1];
    }
    return 0;
}

// length of the symbol at i, 0 if there is none
int symbol_len(const std::string& src, int i) {
    int c = src[i];
    int next = next_byte(src, i);
    if ((c == '!' || c == '<' || c == '>') && next == '=') {
        return 2;
    }
    switch (c) {
        case ',': case '(': case ')': case '*': case '+': case '-': case '/':
        case '%': case '.': case '=': case '<': case '>': case ';':
            return 1;
        default:
            return 0;
    }
}

}  // namespace

bool is_keyword(const std::string& w) {
    static const char* const kKeywords[] = {
        "SELECT", "FROM", "JOIN", "ON", "WHERE", "GROUP", "BY", "ORDER", "LIMIT",
        "EXPLAIN", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "CREATE",
        "INDEX", "AS", "ASC", "DESC", "AND", "OR", "NOT", "CONTAINS", "STARTS",
        "COUNT", "SUM", "MIN", "MAX", "AVG",
    };
    for (const char* k : kKeywords) {
        if (w == k) {
            return true;
        }
    }
    return false;
}

// All tokens of src; the last one is always TEnd.
std::vector<Token> tokenize(const std::string& src) {
    std::vector<Token> toks;
    int n = static_cast<int>(src.size());
    int i = 0;
    while (i < n) {
        int c = src[i];
        if (is_space(c)) {
            i += 1;
            continue;
        }
        int start = i;
        if (is_digit(c)) {
            while (i < n && is_digit(src[i])) {
                i += 1;
            }
            Token t = tok(Tok::TNum, src, start, i);
            if (static_cast<int>(t.text.size()) > MAX_DIGITS) {
                t.kind = Tok::TBad;
            } else {
                t.num = std::stoll(t.text);
            }
            toks.push_back(std::move(t));
        } else if (is_letter(c)) {
            while (i < n && (is_letter(src[i]) || is_digit(src[i]))) {
                i += 1;
            }
            Token t = tok(Tok::TIdent, src, start, i);
            std::string up = upper(t.text);
            if (is_keyword(up)) {
                t.kind = Tok::TKeyword;
                t.word = up;
            } else if (t.text != lower(t.text)) {
                t.kind = Tok::TBad;
            }
            toks.push_back(std::move(t));
        } else if (c == '\'') {
            i += 1;
            while (i < n && src[i] != '\'') {
                i += 1;
            }
            if (i >= n) {
                toks.push_back(tok(Tok::TBad, src, start, n));
            } else {
                i += 1;
                Token t = tok(Tok::TStr, src, start, i);
                t.word = src.substr(start + 1, i - 1 - (start + 1));
                toks.push_back(std::move(t));
            }
        } else {
            int k = symbol_len(src, i);
            if (k == 0) {
                i += 1;
                toks.push_back(tok(Tok::TBad, src, start, i));
            } else {
                i += k;
                toks.push_back(tok(Tok::TSym, src, start, i));
            }
        }
    }
    toks.push_back(Token{Tok::TEnd, "end", "", 0, n, n});
    return toks;
}

}  // namespace lexer
