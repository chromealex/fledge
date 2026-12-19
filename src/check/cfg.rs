//! `target.os`, `target.arch` and `feature("name")` (spec/conditional.md): constants of the build. An `if` on a
//! condition made only of these, constants and literals keeps only the branch that holds, unchecked the other.
use super::*;

impl Checker<'_> {
    /// `target.k` or `feature("x")` as its value, unless a name of the program hides it.
    pub(super) fn configured(&mut self, e: &mut Expr) -> Option<Ty> {
        if let Some(k) = crate::cfg::target_key(e) {
            if !self.free("target") {
                return None;
            }
            let Some(v) = crate::cfg::key(k) else {
                let m = format!("there is no `target.{k}`; there are target.{}", crate::cfg::KEYS.join(", target."));
                self.err("FDG0021", e.sp, m);
                return Some(Ty::Err);
            };
            e.k = EK::Str(v);
            return Some(Ty::Str);
        }
        let f = crate::cfg::feature_call(e)?;
        if self.has_fn("feature") {
            return None;
        }
        match f {
            Ok(n) => {
                e.k = EK::Bool(crate::cfg::feature(n));
                Some(Ty::Bool)
            }
            Err(sp) => {
                self.err("FDG0021", sp, "feature takes a name in quotes: feature(\"gpu\")");
                Some(Ty::Err)
            }
        }
    }
    /// `n` is no local, global, constant or file here.
    fn free(&self, n: &str) -> bool {
        !self.is_local(n) && !self.globals.contains_key(n) && !self.consts.contains_key(n) && !self.is_file(n)
    }
    /// Is the value of `e` known before the program runs: literals, constants, `target.*` and `feature(...)`?
    pub(super) fn fixed(&self, e: &Expr) -> bool {
        if crate::cfg::target_key(e).is_some() && self.free("target") || crate::cfg::feature_call(e).is_some() && !self.has_fn("feature") {
            return true;
        }
        match &e.k {
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) => true,
            EK::Var(n, _) => !self.is_local(n) && !self.globals.contains_key(n) && self.consts.contains_key(n),
            EK::Not(x) | EK::Neg(x) => self.fixed(x),
            EK::Bin(_, l, r) => self.fixed(l) && self.fixed(r),
            _ => false,
        }
    }
}
