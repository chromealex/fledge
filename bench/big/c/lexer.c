#include "lexer.h"

#include <string.h>

enum { MAX_DIGITS = 18 };

static const char *const keywords[] = {
    "SELECT", "FROM",   "JOIN",   "ON",     "WHERE", "GROUP",  "BY",  "ORDER",    "LIMIT",
    "EXPLAIN", "INSERT", "INTO",  "VALUES", "UPDATE", "SET",   "DELETE", "CREATE",
    "INDEX",  "AS",     "ASC",    "DESC",   "AND",   "OR",     "NOT", "CONTAINS", "STARTS",
    "COUNT",  "SUM",    "MIN",    "MAX",    "AVG"};

bool is_keyword(const char *w) {
    for (size_t i = 0; i < sizeof keywords / sizeof keywords[0]; i++)
        if (str_eq(keywords[i], w))
            return true;
    return false;
}

static bool is_digit(int c) {
    return c >= '0' && c <= '9';
}

static bool is_letter(int c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_';
}

static bool is_space(int c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r';
}

static Token tok(Tok kind, const char *src, int pos, int end) {
    char *text = str_slice(src, pos, end);
    Token t = {kind, text, text, 0, pos, end};
    return t;
}

/* the byte after i, or 0 at the end */
static int next_byte(const char *src, int n, int i) {
    if (i + 1 < n)
        return (unsigned char)src[i + 1];
    return 0;
}

/* length of the symbol at i, 0 if there is none */
static int symbol_len(const char *src, int n, int i) {
    int c = (unsigned char)src[i];
    int next = next_byte(src, n, i);
    if ((c == '!' || c == '<' || c == '>') && next == '=')
        return 2;
    switch (c) {
    case ',': case '(': case ')': case '*': case '+': case '-': case '/': case '%': case '.':
    case '=': case '<': case '>': case ';':
        return 1;
    default:
        return 0;
    }
}

TokenVec tokenize(const char *src) {
    TokenVec toks = {NULL, 0, 0};
    int n = (int)strlen(src);
    int i = 0;
    while (i < n) {
        int c = (unsigned char)src[i];
        if (is_space(c)) {
            i += 1;
            continue;
        }
        int start = i;
        if (is_digit(c)) {
            while (i < n && is_digit((unsigned char)src[i]))
                i += 1;
            Token t = tok(TNum, src, start, i);
            if ((int)strlen(t.text) > MAX_DIGITS)
                t.kind = TBad;
            else
                t.num = strtoll(t.text, NULL, 10);
            VEC_PUSH(&toks, t);
        } else if (is_letter(c)) {
            while (i < n && (is_letter((unsigned char)src[i]) || is_digit((unsigned char)src[i])))
                i += 1;
            Token t = tok(TIdent, src, start, i);
            char *up = str_upper(t.text);
            char *low = str_lower(t.text);
            if (is_keyword(up)) {
                t.kind = TKeyword;
                t.word = up;
                up = NULL;
            } else if (!str_eq(t.text, low)) {
                t.kind = TBad;
            }
            free(up);
            free(low);
            VEC_PUSH(&toks, t);
        } else if (c == '\'') {
            i += 1;
            while (i < n && src[i] != '\'')
                i += 1;
            if (i >= n) {
                VEC_PUSH(&toks, tok(TBad, src, start, n));
            } else {
                i += 1;
                Token t = tok(TStr, src, start, i);
                t.word = str_slice(src, start + 1, i - 1);
                VEC_PUSH(&toks, t);
            }
        } else {
            int k = symbol_len(src, n, i);
            if (k == 0) {
                i += 1;
                VEC_PUSH(&toks, tok(TBad, src, start, i));
            } else {
                i += k;
                VEC_PUSH(&toks, tok(TSym, src, start, i));
            }
        }
    }
    Token end = {TEnd, str_dup("end"), str_dup(""), 0, n, n};
    VEC_PUSH(&toks, end);
    return toks;
}
