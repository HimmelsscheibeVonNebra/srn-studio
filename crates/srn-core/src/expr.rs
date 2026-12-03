//! 보상식·가드에 쓰이는 표현식의 AST와 마킹 기반 평가.
//!
//! 문법 (요약):
//!   산술: + - * / , 단항 -, 함수 min(a,b) max(a,b) abs(a)
//!   마킹 참조: #Place            — 해당 장소의 토큰 수
//!   전이율 참조: rate(T)         — 현재 마킹에서 전이 T의 순간 전이율(서버 의미론 반영)
//!   비교: == != < <= > >=        — 논리값
//!   논리: && ||
//! 보상 정의는 `P{ cond }`(조건 확률) 또는 `E{ expr }`(기대값)로 감싼다.

use crate::model::{Marking, Net};
use crate::semantics;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Num(f64),
    Bool(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicOp {
    And,
    Or,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    /// #Place — 토큰 수
    Mark(usize),
    /// rate(T) — 현재 마킹에서의 순간 전이율
    RateOf(usize),
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Cmp(CmpOp, Box<Expr>, Box<Expr>),
    Logic(LogicOp, Box<Expr>, Box<Expr>),
    Call(&'static str, Vec<Expr>),
}

impl Value {
    pub fn as_num(self) -> Result<f64, String> {
        match self {
            Value::Num(v) => Ok(v),
            Value::Bool(b) => Err(format!("숫자가 필요하지만 논리값입니다({b})")),
        }
    }

    pub fn as_bool(self) -> Result<bool, String> {
        match self {
            Value::Bool(b) => Ok(b),
            Value::Num(v) => Err(format!("논리값이 필요하지만 숫자입니다({v})")),
        }
    }
}

pub struct EvalCtx<'a> {
    pub net: &'a Net,
    pub marking: &'a Marking,
}

impl Expr {
    pub fn eval(&self, ctx: &EvalCtx) -> Result<Value, String> {
        match self {
            Expr::Num(v) => Ok(Value::Num(*v)),
            Expr::Mark(p) => Ok(Value::Num(ctx.marking[*p] as f64)),
            Expr::RateOf(t) => Ok(Value::Num(semantics::rate(ctx.net, *t, ctx.marking))),
            Expr::Neg(e) => Ok(Value::Num(-e.eval(ctx)?.as_num()?)),
            Expr::Add(a, b) => Ok(Value::Num(a.eval(ctx)?.as_num()? + b.eval(ctx)?.as_num()?)),
            Expr::Sub(a, b) => Ok(Value::Num(a.eval(ctx)?.as_num()? - b.eval(ctx)?.as_num()?)),
            Expr::Mul(a, b) => Ok(Value::Num(a.eval(ctx)?.as_num()? * b.eval(ctx)?.as_num()?)),
            Expr::Div(a, b) => {
                let d = b.eval(ctx)?.as_num()?;
                if d == 0.0 {
                    Err("0으로 나눴습니다".into())
                } else {
                    Ok(Value::Num(a.eval(ctx)?.as_num()? / d))
                }
            }
            Expr::Cmp(op, a, b) => {
                // ==/!=는 논리값끼리도 허용하고, 그 외는 숫자 비교다.
                let (va, vb) = (a.eval(ctx)?, b.eval(ctx)?);
                let r = match (op, va, vb) {
                    (CmpOp::Eq, Value::Bool(x), Value::Bool(y)) => x == y,
                    (CmpOp::Ne, Value::Bool(x), Value::Bool(y)) => x != y,
                    (op, va, vb) => {
                        let (x, y) = (va.as_num()?, vb.as_num()?);
                        match op {
                            CmpOp::Eq => x == y,
                            CmpOp::Ne => x != y,
                            CmpOp::Lt => x < y,
                            CmpOp::Le => x <= y,
                            CmpOp::Gt => x > y,
                            CmpOp::Ge => x >= y,
                        }
                    }
                };
                Ok(Value::Bool(r))
            }
            Expr::Logic(op, a, b) => {
                let x = a.eval(ctx)?.as_bool()?;
                // 단락 평가: &&에서 앞이 거짓이면 뒤를 보지 않는다(0 나눗셈 등 오류 회피).
                let y = match (op, x) {
                    (LogicOp::And, false) => false,
                    (LogicOp::Or, true) => true,
                    _ => b.eval(ctx)?.as_bool()?,
                };
                Ok(Value::Bool(y))
            }
            Expr::Call(name, args) => {
                let mut nums = Vec::with_capacity(args.len());
                for a in args {
                    nums.push(a.eval(ctx)?.as_num()?);
                }
                let v = match (*name, nums.as_slice()) {
                    ("min", [a, b]) => a.min(*b),
                    ("max", [a, b]) => a.max(*b),
                    ("abs", [a]) => a.abs(),
                    _ => return Err(format!("함수 {name}의 인자 형식이 틀렸습니다")),
                };
                Ok(Value::Num(v))
            }
        }
    }

    /// 보상 벡터 계산용: 논리값은 0/1로 바꿔 숫자를 반환한다.
    pub fn eval_num(&self, ctx: &EvalCtx) -> Result<f64, String> {
        match self.eval(ctx)? {
            Value::Num(v) => Ok(v),
            Value::Bool(b) => Ok(if b { 1.0 } else { 0.0 }),
        }
    }

    /// 사람이 읽는 형태로 되돌리기(오류 메시지·UI 표시용).
    pub fn render(&self, net: &Net) -> String {
        match self {
            Expr::Num(v) => format!("{v}"),
            Expr::Mark(p) => format!("#{}", net.places[*p].name),
            Expr::RateOf(t) => format!("rate({})", net.transitions[*t].name),
            Expr::Neg(e) => format!("-{}", e.render(net)),
            Expr::Add(a, b) => format!("{} + {}", a.render(net), b.render(net)),
            Expr::Sub(a, b) => format!("{} - {}", a.render(net), b.render(net)),
            Expr::Mul(a, b) => format!("{} * {}", a.render(net), b.render(net)),
            Expr::Div(a, b) => format!("{} / {}", a.render(net), b.render(net)),
            Expr::Cmp(op, a, b) => {
                let op = match op {
                    CmpOp::Eq => "==",
                    CmpOp::Ne => "!=",
                    CmpOp::Lt => "<",
                    CmpOp::Le => "<=",
                    CmpOp::Gt => ">",
                    CmpOp::Ge => ">=",
                };
                format!("{} {op} {}", a.render(net), b.render(net))
            }
            Expr::Logic(op, a, b) => format!(
                "{} {} {}",
                a.render(net),
                if matches!(op, LogicOp::And) { "&&" } else { "||" },
                b.render(net)
            ),
            Expr::Call(name, args) => {
                let inner: Vec<String> = args.iter().map(|a| a.render(net)).collect();
                format!("{name}({})", inner.join(", "))
            }
        }
    }
}
