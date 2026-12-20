// One complete lex, including reading and dropping tokens. Compare each token with its source.
use fledge::diag;
#[allow(dead_code)]
mod lexer;
use lexer::T;

fn main() {
    let source = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let tokens = lexer::lex_from(&source, 0, 1).unwrap();
    for token in &tokens {
        let span = token.sp;
        let s = &source[span.s..span.e];
        match &token.t {
            T::Id(name) => assert_eq!(&**name, s),
            T::Str(text) => assert_eq!(&**text, &s[1..s.len()-1]),
            T::Eof => assert_eq!(span.s, source.len()),
            _ => panic!("unexpected token"),
        }
    }
    println!("{}", tokens.len() - 1);
}
