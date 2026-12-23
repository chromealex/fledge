use std::io::{self, Read, Write};

#[derive(Clone, Copy, PartialEq)]
enum Tok {
    Num(i64),
    Op(u8),
}

fn tokens(line: &[u8]) -> Option<Vec<Tok>> {
    let mut ts = Vec::new();
    let mut i = 0;
    while i < line.len() {
        let c = line[i];
        if c == b' ' || c == b'\t' {
            i += 1;
        } else if c.is_ascii_digit() {
            let s = i;
            while i < line.len() && line[i].is_ascii_digit() {
                i += 1;
            }
            if i - s > 12 {
                return None;
            }
            ts.push(Tok::Num(std::str::from_utf8(&line[s..i]).unwrap().parse().unwrap()));
        } else if b"+-*/()".contains(&c) {
            ts.push(Tok::Op(c));
            i += 1;
        } else {
            return None;
        }
    }
    Some(ts)
}

struct P {
    ts: Vec<Tok>,
    pos: usize,
}

impl P {
    fn peek(&self) -> Option<Tok> {
        self.ts.get(self.pos).copied()
    }
    fn expr(&mut self) -> Option<i64> {
        let mut v = self.term()?;
        while let Some(Tok::Op(op @ (b'+' | b'-'))) = self.peek() {
            self.pos += 1;
            let w = self.term()?;
            v = if op == b'+' { v + w } else { v - w };
        }
        Some(v)
    }
    fn term(&mut self) -> Option<i64> {
        let mut v = self.unary()?;
        while let Some(Tok::Op(op @ (b'*' | b'/'))) = self.peek() {
            self.pos += 1;
            let w = self.unary()?;
            if op == b'*' {
                v *= w;
            } else if w == 0 {
                return None;
            } else {
                v /= w;
            }
        }
        Some(v)
    }
    fn unary(&mut self) -> Option<i64> {
        match self.peek()? {
            Tok::Op(b'-') => {
                self.pos += 1;
                Some(-self.unary()?)
            }
            Tok::Op(b'(') => {
                self.pos += 1;
                let v = self.expr()?;
                if self.peek() != Some(Tok::Op(b')')) {
                    return None;
                }
                self.pos += 1;
                Some(v)
            }
            Tok::Num(n) => {
                self.pos += 1;
                Some(n)
            }
            _ => None,
        }
    }
}

fn eval(line: &[u8]) -> Option<i64> {
    let mut p = P { ts: tokens(line)?, pos: 0 };
    let v = p.expr()?;
    if p.pos != p.ts.len() {
        return None;
    }
    Some(v)
}

fn main() {
    let mut text = Vec::new();
    io::stdin().read_to_end(&mut text).unwrap();
    let mut out = io::stdout().lock();
    for line in text.split(|&c| c == b'\n') {
        if line.iter().all(|&c| c == b' ' || c == b'\t') {
            continue;
        }
        match eval(line) {
            Some(v) => writeln!(out, "{}", v).unwrap(),
            None => writeln!(out, "error").unwrap(),
        }
    }
}
