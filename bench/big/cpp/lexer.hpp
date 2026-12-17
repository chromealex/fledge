// Splits a statement into tokens.
#pragma once

#include <cstdint>
#include <string>
#include <vector>

namespace lexer {

enum class Tok {
    TNum,      // digits
    TStr,      // 'text'
    TIdent,    // lower case name
    TKeyword,  // a keyword in any case
    TSym,      // punctuation and operators
    TBad,      // anything the grammar never accepts
    TEnd,      // end of the statement
};

struct Token {
    Tok kind = Tok::TEnd;
    std::string text;   // as written
    std::string word;   // keyword in upper case, or the contents of a string
    std::int64_t num = 0;  // value of a number
    int pos = 0;        // byte offset of the first byte
    int end = 0;        // byte offset after the last byte
};

constexpr int MAX_DIGITS = 18;

bool is_keyword(const std::string& w);
std::vector<Token> tokenize(const std::string& src);

}  // namespace lexer
