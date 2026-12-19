//! Splits a statement into tokens.
const std = @import("std");

pub const Tok = enum {
    num, // digits
    str, // 'text'
    ident, // lower case name
    keyword, // a keyword in any case
    sym, // punctuation and operators
    bad, // anything the grammar never accepts
    end, // end of the statement
};

pub const Token = struct {
    kind: Tok,
    text: []const u8, // as written
    word: []const u8, // keyword in upper case, or the contents of a string
    num: i64 = 0, // value of a number
    pos: usize, // byte offset of the first byte
    end: usize, // byte offset after the last byte
};

const max_digits = 18;

const keywords = [_][]const u8{
    "SELECT",   "FROM",    "JOIN",   "ON",   "WHERE",  "GROUP",  "BY",  "ORDER",
    "LIMIT",    "EXPLAIN", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE",
    "CREATE",   "INDEX",   "AS",     "ASC",  "DESC",   "AND",    "OR",  "NOT",
    "CONTAINS", "STARTS",  "COUNT",  "SUM",  "MIN",    "MAX",    "AVG",
};

pub fn isKeyword(w: []const u8) bool {
    for (keywords) |k| {
        if (std.mem.eql(u8, k, w)) return true;
    }
    return false;
}

fn isLetter(c: u8) bool {
    return std.ascii.isAlphabetic(c) or c == '_';
}

fn isSpace(c: u8) bool {
    return c == ' ' or c == '\t' or c == '\n' or c == '\r';
}

fn tok(kind: Tok, src: []const u8, pos: usize, end: usize) Token {
    const text = src[pos..end];
    return .{ .kind = kind, .text = text, .word = text, .pos = pos, .end = end };
}

/// length of the symbol at i, 0 if there is none
fn symbolLen(src: []const u8, i: usize) usize {
    const c = src[i];
    const next: u8 = if (i + 1 < src.len) src[i + 1] else 0;
    if ((c == '!' or c == '<' or c == '>') and next == '=') return 2;
    return switch (c) {
        ',', '(', ')', '*', '+', '-', '/', '%', '.', '=', '<', '>', ';' => 1,
        else => 0,
    };
}

/// All tokens of src; the last one is always .end.
pub fn tokenize(a: std.mem.Allocator, src: []const u8) ![]Token {
    var toks: std.ArrayList(Token) = .empty;
    const n = src.len;
    var i: usize = 0;
    while (i < n) {
        const c = src[i];
        if (isSpace(c)) {
            i += 1;
            continue;
        }
        const start = i;
        if (std.ascii.isDigit(c)) {
            while (i < n and std.ascii.isDigit(src[i])) i += 1;
            var t = tok(.num, src, start, i);
            if (t.text.len > max_digits) {
                t.kind = .bad;
            } else {
                t.num = std.fmt.parseInt(i64, t.text, 10) catch unreachable;
            }
            try toks.append(a, t);
        } else if (isLetter(c)) {
            while (i < n and (isLetter(src[i]) or std.ascii.isDigit(src[i]))) i += 1;
            var t = tok(.ident, src, start, i);
            const up = try std.ascii.allocUpperString(a, t.text);
            if (isKeyword(up)) {
                t.kind = .keyword;
                t.word = up;
            } else {
                for (t.text) |ch| {
                    if (std.ascii.isUpper(ch)) {
                        t.kind = .bad;
                        break;
                    }
                }
            }
            try toks.append(a, t);
        } else if (c == '\'') {
            i += 1;
            while (i < n and src[i] != '\'') i += 1;
            if (i >= n) {
                try toks.append(a, tok(.bad, src, start, n));
            } else {
                i += 1;
                var t = tok(.str, src, start, i);
                t.word = src[start + 1 .. i - 1];
                try toks.append(a, t);
            }
        } else {
            const k = symbolLen(src, i);
            if (k == 0) {
                i += 1;
                try toks.append(a, tok(.bad, src, start, i));
            } else {
                i += k;
                try toks.append(a, tok(.sym, src, start, i));
            }
        }
    }
    try toks.append(a, .{ .kind = .end, .text = "end", .word = "", .pos = n, .end = n });
    return toks.items;
}
