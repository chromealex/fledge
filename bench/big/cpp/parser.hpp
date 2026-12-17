// Recursive descent parser: statement text to syntax tree.
#pragma once

#include <string>

#include "ast.hpp"

namespace parser {

struct Parsed {
    ast::Stmt stmt;
    std::string err;  // "" when the statement is valid
};

Parsed parse(const std::string& src);

}  // namespace parser
