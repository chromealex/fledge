//! `delete x` (spec/delete.md): what it can free (FDG0035), and a variable that is used after it (FDG0036).
use super::Checker;
use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::fast::{blocks, exprs, parts, var};

impl Checker<'_> {
    /// `x` is the checked operand of `delete`.
    pub(super) fn delete(&mut self, x: &Expr) {
        self.deletes = true;
        let (t, opt) = match self.wrap_of(&x.ty) {
            Some((_, w)) if w.err.is_none() => (w.val, true), // `none`: nothing to free
            _ => (x.ty.clone(), false),
        };
        let why = match &t {
            Ty::Err => return,
            Ty::Struct(_) if self.by_value(&t) => "a value struct is copied where it is stored, so there is no object to free",
            Ty::Struct(i) if self.c_structs.contains(i) => "a `@c` struct has the layout of C, without room for the mark that `delete` leaves",
            Ty::Struct(i) if self.shared_types.contains(i) => "threads share it, and it is freed with its last owner",
            Ty::Struct(_) => return,
            Ty::Arr(_) | Ty::Map(..) if opt => "take the array or map out first: `if let v = x { delete v }`",
            Ty::Arr(_) | Ty::Map(..) => return,
            Ty::Str => "a text never changes and may be shared; the program frees it by itself",
            Ty::Enum(_, 0) => "an enum never changes and may be shared; delete the struct inside it",
            Ty::Fn(..) => "a function value may be shared",
            Ty::Handle(..) => "tasks, channels and mutexes are freed with their last owner",
            Ty::Param(..) => "a type parameter may stand for a number or a text; delete in the code that knows the type",
            _ => "it is a plain value, not an object",
        };
        let m = format!("`delete` frees a struct, an array or a map, found {}: {why}", self.name(&x.ty));
        self.err("FDG0035", x.sp, m);
    }
}

/// Uses of a local variable after `delete v` in the same block, before it gets a new value.
pub(super) fn uses(b: &[Stmt], errs: &mut Vec<Diag>) {
    for (i, s) in b.iter().enumerate() {
        if let SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Delete)), .. }) = &s.k {
            if let EK::Var(n, id) = &a[0].k {
                for next in &b[i + 1..] {
                    let set = matches!(&next.k, SK::Assign(l, None, r) if var(l) == Some(*id) && read(r, *id).is_none());
                    if set || matches!(next.k, SK::Conc(_)) {
                        break;
                    }
                    if let Some(sp) = read_in(next, *id) {
                        errs.push(Diag::new("FDG0036", sp, format!("`{n}` was deleted in line {}; use it before `delete`, or give it a new value first", s.sp.line)));
                        break;
                    }
                }
            }
        }
        if !matches!(s.k, SK::Conc(_)) {
            blocks(s).into_iter().for_each(|x| uses(x, errs));
        }
    }
}

/// The first place in `e` that names local `id`
fn read(e: &Expr, id: usize) -> Option<Span> {
    if var(e) == Some(id) {
        return Some(e.sp);
    }
    let mut at = None;
    parts(e, &mut |x| at = at.or_else(|| read(x, id)));
    at
}

fn read_in(s: &Stmt, id: usize) -> Option<Span> {
    if matches!(s.k, SK::Conc(_)) {
        return None;
    }
    exprs(s).into_iter().find_map(|(e, _)| read(e, id)).or_else(|| blocks(s).into_iter().flatten().find_map(|s| read_in(s, id)))
}
