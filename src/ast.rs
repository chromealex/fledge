use crate::diag::Span;

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Str,
    Void,
    Arr(Box<Ty>),
    Struct(usize),
    /// type of an expression that already produced an error
    Err,
}

#[derive(Clone, Debug)]
pub enum TyEx {
    Name(String, Span),
    Arr(Box<TyEx>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Or, And, Eq, Ne, Lt, Le, Gt, Ge, BitOr, BitXor, BitAnd, Shl, Shr, Add, Sub, Mul, Div, Rem,
}
impl Op {
    pub fn is_cmp(self) -> bool {
        matches!(self, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum B {
    Print, Str, Len, Push, Pop, Array, Int, Float, Sqrt, Floor, Slice, Chr,
    Args, ReadInput, ReadFile, WriteFile, FileExists, IsInt, IsFloat, Exit,
}
pub const BUILTINS: &[(&str, B, usize)] = &[
    ("print", B::Print, 1), ("str", B::Str, 1), ("len", B::Len, 1), ("push", B::Push, 2),
    ("pop", B::Pop, 1), ("array", B::Array, 2), ("int", B::Int, 1), ("float", B::Float, 1),
    ("sqrt", B::Sqrt, 1), ("floor", B::Floor, 1), ("slice", B::Slice, 3), ("chr", B::Chr, 1),
    ("args", B::Args, 0), ("read_input", B::ReadInput, 0), ("read_file", B::ReadFile, 1), ("write_file", B::WriteFile, 2),
    ("file_exists", B::FileExists, 1), ("is_int", B::IsInt, 1), ("is_float", B::IsFloat, 1), ("exit", B::Exit, 1),
];

#[derive(Clone, Copy, Debug)]
pub enum Callee {
    Unresolved,
    User(usize),
    Builtin(B),
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub k: EK,
    pub sp: Span,
    pub ty: Ty,
    /// written in ( ), which `sp` includes
    pub paren: bool,
    /// levels below this one, so the parser can refuse trees too deep to walk
    pub height: usize,
}
#[derive(Clone, Debug)]
pub struct Init {
    pub name: String,
    pub sp: Span,
    pub idx: usize,
    pub val: Expr,
}
#[derive(Clone, Debug)]
pub enum EK {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Var(String, usize),
    Bin(Op, Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Call(String, Span, Vec<Expr>, Callee),
    Index(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, String, Span, usize),
    Array(Vec<Expr>),
    Struct(String, Vec<Init>),
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub k: SK,
    pub sp: Span,
}
#[derive(Clone, Debug)]
pub enum SK {
    /// name, name span, `let`/`var` span, mutable, type, value, local id
    Let(String, Span, Span, bool, Option<TyEx>, Expr, usize),
    Assign(Expr, Option<Op>, Expr),
    Expr(Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    For(String, Span, Expr, Expr, Vec<Stmt>, usize),
    Return(Option<Expr>),
    Break,
    Continue,
    Assert(Expr),
}

#[derive(Clone, Debug)]
pub struct Func {
    pub name: String,
    pub sp: Span,
    pub params: Vec<(String, Span, TyEx)>,
    pub ret: Option<TyEx>,
    pub body: Vec<Stmt>,
    pub is_test: bool,
    // filled in by the checker
    pub nparams: usize,
    pub locals: Vec<Ty>,
    pub ret_ty: Ty,
}
#[derive(Clone, Debug)]
pub struct Struct {
    pub name: String,
    pub sp: Span,
    pub fields: Vec<(String, Span, TyEx)>,
    pub tys: Vec<Ty>,
}
#[derive(Clone, Debug, Default)]
pub struct Prog {
    pub funcs: Vec<Func>,
    pub structs: Vec<Struct>,
}

impl Expr {
    /// True when evaluating this cannot call user code or resize an array.
    pub fn is_simple(&self) -> bool {
        match &self.k {
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) => true,
            EK::Bin(_, l, r) | EK::Index(l, r) => l.is_simple() && r.is_simple(),
            EK::Neg(x) | EK::Not(x) | EK::Field(x, ..) => x.is_simple(),
            EK::Array(_) | EK::Struct(..) => false,
            EK::Call(_, _, a, c) => !matches!(c, Callee::User(_) | Callee::Builtin(B::Push | B::Pop)) && a.iter().all(|x| x.is_simple()),
        }
    }
}
