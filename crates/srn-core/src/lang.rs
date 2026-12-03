//! 자체 DSL `.srn`의 어휘 분석과 파싱, 이름 해결.
//!
//! 최상위 문법:
//! ```text
//! program  := (netdef | paramdef | solve)*
//! netdef   := 'net' IDENT '{' (placedef | transdef | rewarddef)* '}'
//! placedef := 'place' IDENT ('tokens' constexpr)? ';'
//! transdef := ('timed' | 'immediate') IDENT '{' transitem* '}'
//! transitem := 'in' arclist ';' | 'out' arclist ';' | 'inh' arclist ';'
//!            | 'read' arclist ';'
//!            | 'mean' constexpr ';' | 'rate' constexpr ';'
//!            | 'weight' constexpr ';' | 'priority' constexpr ';'
//!            | 'server' ('single'|'infinite') ';' | 'guard' expr ';'
//! arclist  := arc (',' arc)*        arc := (NUM '*')? IDENT
//! rewarddef := 'reward' IDENT '=' ('P' | 'E') '{' expr '}' ';'
//! paramdef := 'param' IDENT '=' constexpr ';'
//! solve    := 'solve' ('transient' dotted 'at' timelist
//!                   | 'stationary' dotted
//!                   | 'integral' dotted 'from' constexpr 'to' constexpr
//!                   | 'mtta' IDENT | 'invariants' IDENT
//!                   | 'reachability' IDENT | 'matrices' IDENT
//!                   | 'sweep' ('stationary' dotted | 'mtta' IDENT)
//!                     'over' IDENT ('at' timelist
//!                                  | 'from' constexpr 'to' constexpr 'step' constexpr)) ';'
//! dotted   := IDENT '.' IDENT       timelist := constexpr | '[' constexpr (',' constexpr)* ']'
//! ```
//! constexpr은 이미 정의된 param과 숫자로만 이루어진 산술식이다.

use crate::expr::{CmpOp, Expr, LogicOp};
use crate::model::{ArcRef, Marking, Net, ServerSem, TKind, Transition};
use std::collections::HashMap;
use std::fmt;

// ---------------- 어휘 분석 ----------------

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(f64),
    Dot,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    LParen,
    RParen,
    Comma,
    Semi,
    Star,
    Hash,
    Plus,
    Minus,
    Slash,
    Eq,   // =
    EqEq, // ==
    Ne,   // !=
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
}

#[derive(Debug)]
pub struct SyntaxError {
    pub msg: String,
    pub line: u32,
    pub col: u32,
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "구문 오류 ({}:{} {})", self.line, self.col, self.msg)
    }
}

pub fn lex(src: &str) -> Result<Vec<(Tok, u32, u32)>, SyntaxError> {
    let mut out = Vec::new();
    let bytes: Vec<char> = src.chars().collect();
    let (mut i, mut line, mut col) = (0usize, 1u32, 1u32);
    let mkerr = |msg: &str, line: u32, col: u32| SyntaxError { msg: msg.to_string(), line, col };

    while i < bytes.len() {
        let c = bytes[i];
        let (l, cc) = (line, col);
        match c {
            '\n' => {
                i += 1;
                line += 1;
                col = 1;
            }
            ' ' | '\t' | '\r' => {
                i += 1;
                col += 1;
            }
            '/' if i + 1 < bytes.len() && bytes[i + 1] == '/' => {
                while i < bytes.len() && bytes[i] != '\n' {
                    i += 1;
                    col += 1;
                }
            }
            '/' if i + 1 < bytes.len() && bytes[i + 1] == '*' => {
                i += 2;
                col += 2;
                let mut closed = false;
                while i < bytes.len() {
                    if bytes[i] == '*' && i + 1 < bytes.len() && bytes[i + 1] == '/' {
                        i += 2;
                        col += 2;
                        closed = true;
                        break;
                    }
                    if bytes[i] == '\n' {
                        line += 1;
                        col = 1;
                    } else {
                        col += 1;
                    }
                    i += 1;
                }
                if !closed {
                    return Err(mkerr("주석이 닫히지 않았습니다", l, cc));
                }
            }
            '{' | '}' | '[' | ']' | '(' | ')' | ',' | ';' | '*' | '#' | '+' | '-' | '/' | '.' => {
                let t = match c {
                    '{' => Tok::LBrace,
                    '}' => Tok::RBrace,
                    '[' => Tok::LBracket,
                    ']' => Tok::RBracket,
                    '(' => Tok::LParen,
                    ')' => Tok::RParen,
                    ',' => Tok::Comma,
                    ';' => Tok::Semi,
                    '*' => Tok::Star,
                    '#' => Tok::Hash,
                    '+' => Tok::Plus,
                    '-' => Tok::Minus,
                    '.' => Tok::Dot,
                    _ => Tok::Slash,
                };
                out.push((t, l, cc));
                i += 1;
                col += 1;
            }
            '=' => {
                if i + 1 < bytes.len() && bytes[i + 1] == '=' {
                    out.push((Tok::EqEq, l, cc));
                    i += 2;
                    col += 2;
                } else {
                    out.push((Tok::Eq, l, cc));
                    i += 1;
                    col += 1;
                }
            }
            '!' => {
                if i + 1 < bytes.len() && bytes[i + 1] == '=' {
                    out.push((Tok::Ne, l, cc));
                    i += 2;
                    col += 2;
                } else {
                    return Err(mkerr("'!'는 '!='로만 쓸 수 있습니다", l, cc));
                }
            }
            '<' => {
                let eq = i + 1 < bytes.len() && bytes[i + 1] == '=';
                out.push((if eq { Tok::Le } else { Tok::Lt }, l, cc));
                i += if eq { 2 } else { 1 };
                col += if eq { 2 } else { 1 };
            }
            '>' => {
                let eq = i + 1 < bytes.len() && bytes[i + 1] == '=';
                out.push((if eq { Tok::Ge } else { Tok::Gt }, l, cc));
                i += if eq { 2 } else { 1 };
                col += if eq { 2 } else { 1 };
            }
            '&' => {
                if i + 1 < bytes.len() && bytes[i + 1] == '&' {
                    out.push((Tok::AndAnd, l, cc));
                    i += 2;
                    col += 2;
                } else {
                    return Err(mkerr("'&'는 '&&'로만 쓸 수 있습니다", l, cc));
                }
            }
            '|' => {
                if i + 1 < bytes.len() && bytes[i + 1] == '|' {
                    out.push((Tok::OrOr, l, cc));
                    i += 2;
                    col += 2;
                } else {
                    return Err(mkerr("'|'는 '||'로만 쓸 수 있습니다", l, cc));
                }
            }
            '0'..='9' => {
                let start = i;
                let mut saw_dot = false;
                while i < bytes.len() {
                    let ch = bytes[i];
                    if ch.is_ascii_digit() {
                        i += 1;
                        col += 1;
                    } else if ch == '.' && !saw_dot {
                        saw_dot = true;
                        i += 1;
                        col += 1;
                    } else {
                        break;
                    }
                }
                // 지수 표기 1e-3
                if i < bytes.len() && (bytes[i] == 'e' || bytes[i] == 'E') {
                    let mut j = i + 1;
                    if j < bytes.len() && (bytes[j] == '+' || bytes[j] == '-') {
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j].is_ascii_digit() {
                        while j < bytes.len() && bytes[j].is_ascii_digit() {
                            j += 1;
                        }
                        i = j;
                        col += (j - start) as u32;
                    }
                }
                let s: String = bytes[start..i].iter().collect();
                let v: f64 = s
                    .parse()
                    .map_err(|_| mkerr(&format!("숫자가 아닙니다: {s}"), l, cc))?;
                out.push((Tok::Num(v), l, cc));
            }
            _ if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_alphanumeric() || bytes[i] == '_') {
                    i += 1;
                    col += 1;
                }
                let s: String = bytes[start..i].iter().collect();
                out.push((Tok::Ident(s), l, cc));
            }
            _ => return Err(mkerr(&format!("쓸 수 없는 문자입니다: {c:?}"), l, cc)),
        }
    }
    Ok(out)
}

// ---------------- AST (이름 해결 전) ----------------

#[derive(Debug, Clone)]
pub enum AExpr {
    Num(f64),
    Mark(String),
    RateOf(String),
    Ident(String), // param 참조
    Neg(Box<AExpr>),
    Add(Box<AExpr>, Box<AExpr>),
    Sub(Box<AExpr>, Box<AExpr>),
    Mul(Box<AExpr>, Box<AExpr>),
    Div(Box<AExpr>, Box<AExpr>),
    Cmp(CmpOp, Box<AExpr>, Box<AExpr>),
    Logic(LogicOp, Box<AExpr>, Box<AExpr>),
    Call(String, Vec<AExpr>),
}

#[derive(Debug, Clone)]
pub struct ATrans {
    pub name: String,
    pub kind: TKind,
    pub mean: Option<f64>,
    pub rate: Option<f64>,
    pub weight: f64,
    pub priority: i64,
    pub server: ServerSem,
    pub ins: Vec<(String, u32)>,
    pub outs: Vec<(String, u32)>,
    pub inhs: Vec<(String, u32)>,
    pub reads: Vec<(String, u32)>,
    pub guard: Option<AExpr>,
    pub line: u32,
}

#[derive(Debug, Clone)]
pub enum AAgg {
    Prob(AExpr),
    Mean(AExpr),
}

#[derive(Debug)]
pub struct ANet {
    pub name: String,
    pub places: Vec<(String, u32)>,
    pub trans: Vec<ATrans>,
    pub rewards: Vec<(String, AAgg)>,
    pub line: u32,
}

#[derive(Debug)]
pub enum ASolve {
    Transient { net: String, reward: String, times: Vec<f64> },
    Stationary { net: String, reward: String },
    Integral { net: String, reward: String, from: f64, to: f64 },
    Mtta { net: String },
    Invariants { net: String },
    Reachability { net: String },
    Matrices { net: String },
    SimTransient { net: String, reward: String, times: Vec<f64>, reps: usize, seed: u64 },
    SimStationary { net: String, reward: String, warmup: f64, batches: usize, batchlen: f64, seed: u64 },
    Sweep {
        /// "stationary" | "mtta"
        kind: String,
        net: String,
        reward: Option<String>,
        param: String,
        values: Vec<f64>,
    },
}

#[derive(Debug, Default)]
pub struct Ast {
    pub nets: Vec<ANet>,
    pub solves: Vec<ASolve>,
}

// ---------------- 파서 ----------------

struct Parser {
    toks: Vec<(Tok, u32, u32)>,
    pos: usize,
    params: HashMap<String, f64>,
    /// sweep 실행용 param 덮어쓰기(소스의 param 정의보다 우선한다).
    overrides: HashMap<String, f64>,
}

impl Parser {
    fn cur(&self) -> &(Tok, u32, u32) {
        static EOF: (Tok, u32, u32) = (Tok::Semi, 0, 0);
        self.toks.get(self.pos).unwrap_or(&EOF)
    }

    fn err<T>(&self, msg: impl Into<String>) -> Result<T, SyntaxError> {
        let (_, l, c) = self.cur();
        Err(SyntaxError { msg: msg.into(), line: *l, col: *c })
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if &self.cur().0 == t {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, t: Tok, what: &str) -> Result<(), SyntaxError> {
        if self.cur().0 == t {
            self.pos += 1;
            Ok(())
        } else {
            self.err(format!("{what}이(가) 필요합니다. 현재 토큰이 이상합니다"))
        }
    }

    fn ident(&mut self, what: &str) -> Result<(String, u32), SyntaxError> {
        let (t, l, _) = self.cur().clone();
        match t {
            Tok::Ident(s) => {
                self.pos += 1;
                Ok((s, l))
            }
            _ => self.err(format!("{what}에 식별자가 필요합니다")),
        }
    }

    fn kw(&mut self, kw: &str) -> bool {
        if let Tok::Ident(s) = &self.cur().0 {
            if s == kw {
                self.pos += 1;
                return true;
            }
        }
        false
    }

    fn expect_kw(&mut self, kw: &str) -> Result<(), SyntaxError> {
        if self.kw(kw) {
            Ok(())
        } else {
            self.err(format!("'{kw}' 키워드가 필요합니다"))
        }
    }

    // ---- 상수식: param과 숫자만 ----

    fn parse_const(&mut self) -> Result<f64, SyntaxError> {
        let e = self.parse_expr()?;
        self.eval_const(&e)
    }

    fn eval_const(&self, e: &AExpr) -> Result<f64, SyntaxError> {
        let num = |x: &AExpr| self.eval_const(x);
        Ok(match e {
            AExpr::Num(v) => *v,
            AExpr::Ident(n) => *self
                .overrides
                .get(n)
                .or_else(|| self.params.get(n))
                .ok_or_else(|| SyntaxError { msg: format!("정의되지 않은 param: {n}"), line: 0, col: 0 })?,
            AExpr::Neg(a) => -num(a)?,
            AExpr::Add(a, b) => num(a)? + num(b)?,
            AExpr::Sub(a, b) => num(a)? - num(b)?,
            AExpr::Mul(a, b) => num(a)? * num(b)?,
            AExpr::Div(a, b) => {
                let d = num(b)?;
                if d == 0.0 {
                    return Err(SyntaxError { msg: "상수식에서 0으로 나눴습니다".into(), line: 0, col: 0 });
                }
                num(a)? / d
            }
            _ => return Err(SyntaxError { msg: "이 자리에는 param/숫자 상수식만 쓸 수 있습니다".into(), line: 0, col: 0 }),
        })
    }

    // ---- 표현식 ----

    fn parse_expr(&mut self) -> Result<AExpr, SyntaxError> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<AExpr, SyntaxError> {
        let mut l = self.parse_and()?;
        while matches!(self.cur().0, Tok::OrOr) {
            self.pos += 1;
            let r = self.parse_and()?;
            l = AExpr::Logic(LogicOp::Or, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn parse_and(&mut self) -> Result<AExpr, SyntaxError> {
        let mut l = self.parse_cmp()?;
        while matches!(self.cur().0, Tok::AndAnd) {
            self.pos += 1;
            let r = self.parse_cmp()?;
            l = AExpr::Logic(LogicOp::And, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn parse_cmp(&mut self) -> Result<AExpr, SyntaxError> {
        let l = self.parse_add()?;
        let op = match self.cur().0 {
            Tok::EqEq => Some(CmpOp::Eq),
            Tok::Ne => Some(CmpOp::Ne),
            Tok::Lt => Some(CmpOp::Lt),
            Tok::Le => Some(CmpOp::Le),
            Tok::Gt => Some(CmpOp::Gt),
            Tok::Ge => Some(CmpOp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.pos += 1;
            let r = self.parse_add()?;
            return Ok(AExpr::Cmp(op, Box::new(l), Box::new(r)));
        }
        Ok(l)
    }

    fn parse_add(&mut self) -> Result<AExpr, SyntaxError> {
        let mut l = self.parse_mul()?;
        loop {
            let op = match self.cur().0 {
                Tok::Plus => AExpr::Add as fn(Box<AExpr>, Box<AExpr>) -> AExpr,
                Tok::Minus => AExpr::Sub as fn(Box<AExpr>, Box<AExpr>) -> AExpr,
                _ => break,
            };
            self.pos += 1;
            let r = self.parse_mul()?;
            l = op(Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn parse_mul(&mut self) -> Result<AExpr, SyntaxError> {
        let mut l = self.parse_unary()?;
        loop {
            let op = match self.cur().0 {
                Tok::Star => AExpr::Mul as fn(Box<AExpr>, Box<AExpr>) -> AExpr,
                Tok::Slash => AExpr::Div as fn(Box<AExpr>, Box<AExpr>) -> AExpr,
                _ => break,
            };
            self.pos += 1;
            let r = self.parse_unary()?;
            l = op(Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn parse_unary(&mut self) -> Result<AExpr, SyntaxError> {
        if matches!(self.cur().0, Tok::Minus) {
            self.pos += 1;
            return Ok(AExpr::Neg(Box::new(self.parse_unary()?)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<AExpr, SyntaxError> {
        let (t, l, _) = self.cur().clone();
        match t {
            Tok::Num(v) => {
                self.pos += 1;
                Ok(AExpr::Num(v))
            }
            Tok::Hash => {
                self.pos += 1;
                let (name, _) = self.ident("# 뒤에는 장소 이름")?;
                Ok(AExpr::Mark(name))
            }
            Tok::LParen => {
                self.pos += 1;
                let e = self.parse_expr()?;
                self.expect(Tok::RParen, "')'")?;
                Ok(e)
            }
            Tok::Ident(name) => {
                self.pos += 1;
                if matches!(self.cur().0, Tok::LParen) {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if !matches!(self.cur().0, Tok::RParen) {
                        loop {
                            args.push(self.parse_expr()?);
                            if !self.eat(&Tok::Comma) {
                                break;
                            }
                        }
                    }
                    self.expect(Tok::RParen, "')'")?;
                    if name == "rate" {
                        if args.len() != 1 {
                            return self.err("rate(T)는 전이 이름 하나만 받습니다");
                        }
                        if let AExpr::Ident(tname) = &args[0] {
                            return Ok(AExpr::RateOf(tname.clone()));
                        }
                        return self.err("rate() 안에는 전이 이름을 적어야 합니다");
                    }
                    Ok(AExpr::Call(name, args))
                } else {
                    Ok(AExpr::Ident(name))
                }
            }
            _ => self.err(format!("식이 올 수 없는 토큰입니다 (행 {l})")),
        }
    }

    // ---- arc 목록 ----

    fn parse_arclist(&mut self) -> Result<Vec<(String, u32)>, SyntaxError> {
        let mut out = Vec::new();
        loop {
            let mut mult: u32 = 1;
            if let Tok::Num(v) = self.cur().0 {
                if v < 0.0 || v.fract() != 0.0 || v > u32::MAX as f64 {
                    return self.err("arc 다중성은 0 이상의 정수여야 합니다");
                }
                mult = v as u32;
                self.pos += 1;
                self.expect(Tok::Star, "'*'")?;
            }
            let (name, _) = self.ident("arc 장소 이름")?;
            out.push((name, mult));
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        Ok(out)
    }

    // ---- net 정의 ----

    fn parse_net(&mut self, line: u32) -> Result<ANet, SyntaxError> {
        let (name, _) = self.ident("'net' 뒤 이름")?;
        self.expect(Tok::LBrace, "'{'")?;
        let mut net = ANet { name, places: Vec::new(), trans: Vec::new(), rewards: Vec::new(), line };
        loop {
            if self.eat(&Tok::RBrace) {
                break;
            }
            if self.kw("place") {
                let (pname, _) = self.ident("장소 이름")?;
                let mut tokens: u32 = 0;
                if self.kw("tokens") {
                    let v = self.parse_const()?;
                    if v < 0.0 || v.fract() != 0.0 || v > u32::MAX as f64 {
                        return self.err("초기 토큰 수는 0 이상의 정수여야 합니다");
                    }
                    tokens = v as u32;
                }
                self.expect(Tok::Semi, "';'")?;
                if net.places.iter().any(|(n, _)| *n == pname) {
                    return self.err(format!("장소 {pname}이(가) 두 번 정의되었습니다"));
                }
                net.places.push((pname, tokens));
            } else if matches!(&self.cur().0, Tok::Ident(s) if s == "timed" || s == "immediate") {
                let kind = if self.kw("timed") {
                    TKind::Timed
                } else {
                    self.kw("immediate"); // 위 peek에서 일치함을 확인했다
                    TKind::Immediate
                };
                net.trans.push(self.parse_trans(kind)?);
            } else if self.kw("reward") {
                let (rname, _) = self.ident("보상 이름")?;
                self.expect(Tok::Eq, "'='")?;
                let agg_start = self.cur().1;
                let agg = if self.kw("P") {
                    self.expect(Tok::LBrace, "'{'")?;
                    let e = self.parse_expr()?;
                    self.expect(Tok::RBrace, "'}'")?;
                    AAgg::Prob(e)
                } else if self.kw("E") {
                    self.expect(Tok::LBrace, "'{'")?;
                    let e = self.parse_expr()?;
                    self.expect(Tok::RBrace, "'}'")?;
                    AAgg::Mean(e)
                } else {
                    let _ = agg_start;
                    return self.err("보상은 P{...} 또는 E{...} 형식이어야 합니다");
                };
                self.expect(Tok::Semi, "';'")?;
                if net.rewards.iter().any(|(n, _)| *n == rname) {
                    return self.err(format!("보상 {rname}이(가) 두 번 정의되었습니다"));
                }
                net.rewards.push((rname, agg));
            } else {
                return self.err("net 안에는 place / timed / immediate / reward만 올 수 있습니다");
            }
        }
        Ok(net)
    }

    fn parse_trans(&mut self, kind: TKind) -> Result<ATrans, SyntaxError> {
        let (name, line) = self.ident("전이 이름")?;
        self.expect(Tok::LBrace, "'{'")?;
        let mut t = ATrans {
            name,
            kind,
            mean: None,
            rate: None,
            weight: 1.0,
            priority: 1,
            server: ServerSem::Single,
            ins: Vec::new(),
            outs: Vec::new(),
            inhs: Vec::new(),
            reads: Vec::new(),
            guard: None,
            line,
        };
        loop {
            if self.eat(&Tok::RBrace) {
                break;
            }
            if self.kw("in") {
                let list = self.parse_arclist()?;
                Self::append_unique(&mut t.ins, list, "입력 arc")?;
                self.expect(Tok::Semi, "';'")?;
            } else if self.kw("out") {
                let list = self.parse_arclist()?;
                Self::append_unique(&mut t.outs, list, "출력 arc")?;
                self.expect(Tok::Semi, "';'")?;
            } else if self.kw("inh") {
                let list = self.parse_arclist()?;
                Self::append_unique(&mut t.inhs, list, "inhibitor arc")?;
                self.expect(Tok::Semi, "';'")?;
            } else if self.kw("read") {
                let list = self.parse_arclist()?;
                Self::append_unique(&mut t.reads, list, "read arc")?;
                self.expect(Tok::Semi, "';'")?;
            } else if self.kw("mean") {
                t.mean = Some(self.parse_const()?);
                self.expect(Tok::Semi, "';'")?;
            } else if self.kw("rate") {
                let v = self.parse_const()?;
                if v <= 0.0 {
                    return self.err("rate는 양수여야 합니다");
                }
                t.rate = Some(v);
                self.expect(Tok::Semi, "';'")?;
            } else if self.kw("weight") {
                t.weight = self.parse_const()?;
                self.expect(Tok::Semi, "';'")?;
            } else if self.kw("priority") {
                let v = self.parse_const()?;
                if v.fract() != 0.0 || v < i64::MIN as f64 || v > i64::MAX as f64 {
                    return self.err("priority는 정수여야 합니다");
                }
                t.priority = v as i64;
                self.expect(Tok::Semi, "';'")?;
            } else if self.kw("server") {
                if self.kw("single") {
                    t.server = ServerSem::Single;
                } else if self.kw("infinite") {
                    t.server = ServerSem::Infinite;
                } else {
                    return self.err("server는 single 또는 infinite입니다");
                }
                self.expect(Tok::Semi, "';'")?;
            } else if self.kw("guard") {
                t.guard = Some(self.parse_expr()?);
                self.expect(Tok::Semi, "';'")?;
            } else {
                return self.err("전이 속성이 올 수 없는 토큰입니다 (in/out/inh/read/mean/rate/weight/priority/server/guard)");
            }
        }
        match t.kind {
            TKind::Timed => {
                if t.mean.is_some() && t.rate.is_some() {
                    return self.err("mean과 rate는 함께 쓸 수 없습니다");
                }
                if t.mean.is_none() && t.rate.is_none() {
                    return self.err(format!("timed 전이 {}에는 mean 또는 rate가 필요합니다", t.name));
                }
                if t.mean == Some(0.0) {
                    return self.err("mean은 0일 수 없습니다");
                }
            }
            TKind::Immediate => {
                if t.mean.is_some() || t.rate.is_some() {
                    return self.err("immediate 전이에는 mean/rate를 쓸 수 없습니다");
                }
            }
        }
        Ok(t)
    }

    fn append_unique(
        dst: &mut Vec<(String, u32)>,
        list: Vec<(String, u32)>,
        what: &str,
    ) -> Result<(), SyntaxError> {
        for (name, mult) in list {
            if dst.iter().any(|(n, _)| *n == name) {
                return Err(SyntaxError {
                    msg: format!("{what}에 장소 {name}이(가) 중복됩니다"),
                    line: 0,
                    col: 0,
                });
            }
            dst.push((name, mult));
        }
        Ok(())
    }
}

pub fn parse(src: &str) -> Result<Ast, SyntaxError> {
    parse_with_overrides(src, &[])
}

/// 지정한 param을 강제 값으로 덮어쓴 채 파싱한다(sweep 각 지점 계산용).
pub fn parse_with_overrides(src: &str, overrides: &[(&str, f64)]) -> Result<Ast, SyntaxError> {
    let toks = lex(src)?;
    let mut p = Parser {
        toks,
        pos: 0,
        params: HashMap::new(),
        overrides: overrides.iter().map(|&(k, v)| (k.to_string(), v)).collect(),
    };
    let mut ast = Ast::default();
    loop {
        if p.pos >= p.toks.len() {
            break;
        }
        let (_, line, _) = p.cur().clone();
        if p.kw("net") {
            let n = p.parse_net(line)?;
            if ast.nets.iter().any(|x| x.name == n.name) {
                return p.err(format!("net {}이(가) 두 번 정의되었습니다", n.name));
            }
            ast.nets.push(n);
        } else if p.kw("param") {
            let (name, _) = p.ident("param 이름")?;
            p.expect(Tok::Eq, "'='")?;
            let v = p.parse_const()?;
            p.expect(Tok::Semi, "';'")?;
            p.params.insert(name, v);
        } else if p.kw("solve") {
            ast.solves.push(p.parse_solve()?);
        } else {
            return p.err("최상위 수준에는 net / param / solve만 올 수 있습니다");
        }
    }
    Ok(ast)
}

impl Parser {
    fn parse_solve(&mut self) -> Result<ASolve, SyntaxError> {
        let s = if self.kw("transient") {
            let (net, reward) = self.parse_dotted()?;
            self.expect_kw("at")?;
            let mut times = Vec::new();
            if self.eat(&Tok::LBracket) {
                loop {
                    let v = self.parse_const()?;
                    if v < 0.0 {
                        return self.err("시점은 0 이상이어야 합니다");
                    }
                    times.push(v);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(Tok::RBracket, "']'")?;
            } else {
                let v = self.parse_const()?;
                if v < 0.0 {
                    return self.err("시점은 0 이상이어야 합니다");
                }
                times.push(v);
            }
            if times.is_empty() {
                return self.err("시점 목록이 비어 있습니다");
            }
            ASolve::Transient { net, reward, times }
        } else if self.kw("stationary") {
            let (net, reward) = self.parse_dotted()?;
            ASolve::Stationary { net, reward }
        } else if self.kw("integral") {
            let (net, reward) = self.parse_dotted()?;
            self.expect_kw("from")?;
            let from = self.parse_const()?;
            self.expect_kw("to")?;
            let to = self.parse_const()?;
            if from < 0.0 || to <= from {
                return self.err("integral은 from ≥ 0, to > from이어야 합니다");
            }
            ASolve::Integral { net, reward, from, to }
        } else if self.kw("mtta") {
            let (net, _) = self.ident("'mtta' 뒤 net 이름")?;
            ASolve::Mtta { net }
        } else if self.kw("invariants") {
            let (net, _) = self.ident("'invariants' 뒤 net 이름")?;
            ASolve::Invariants { net }
        } else if self.kw("reachability") {
            let (net, _) = self.ident("'reachability' 뒤 net 이름")?;
            ASolve::Reachability { net }
        } else if self.kw("matrices") {
            let (net, _) = self.ident("'matrices' 뒤 net 이름")?;
            ASolve::Matrices { net }
        } else if self.kw("simulate") {
            if self.kw("transient") {
                let (net, reward) = self.parse_dotted()?;
                self.expect_kw("at")?;
                let mut times = Vec::new();
                if self.eat(&Tok::LBracket) {
                    loop {
                        let v = self.parse_const()?;
                        if v < 0.0 {
                            return self.err("시점은 0 이상이어야 합니다");
                        }
                        times.push(v);
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                    }
                    self.expect(Tok::RBracket, "']'")?;
                } else {
                    times.push(self.parse_const()?);
                }
                if times.is_empty() {
                    return self.err("시점 목록이 비어 있습니다");
                }
                let mut reps = 200.0_f64;
                let mut seed = 1.0_f64;
                loop {
                    if self.kw("reps") {
                        reps = self.parse_const()?;
                    } else if self.kw("seed") {
                        seed = self.parse_const()?;
                    } else {
                        break;
                    }
                }
                if reps.fract() != 0.0 || reps < 2.0 || reps > 100_000.0 {
                    return self.err("reps는 2 이상 100000 이하의 정수여야 합니다");
                }
                if seed.fract() != 0.0 || seed < 0.0 || seed > 9e15 {
                    return self.err("seed는 0 이상의 정수여야 합니다");
                }
                ASolve::SimTransient {
                    net, reward, times, reps: reps as usize, seed: seed as u64,
                }
            } else if self.kw("stationary") {
                let (net, reward) = self.parse_dotted()?;
                let mut warmup = 1000.0_f64;
                let mut batches = 20.0_f64;
                let mut batchlen = 500.0_f64;
                let mut seed = 1.0_f64;
                loop {
                    if self.kw("warmup") {
                        warmup = self.parse_const()?;
                    } else if self.kw("batches") {
                        batches = self.parse_const()?;
                    } else if self.kw("batchlen") {
                        batchlen = self.parse_const()?;
                    } else if self.kw("seed") {
                        seed = self.parse_const()?;
                    } else {
                        break;
                    }
                }
                if warmup < 0.0 {
                    return self.err("warmup은 0 이상이어야 합니다");
                }
                if batches.fract() != 0.0 || batches < 2.0 || batches > 10_000.0 {
                    return self.err("batches는 2 이상 10000 이하의 정수여야 합니다");
                }
                if batchlen <= 0.0 {
                    return self.err("batchlen은 양수여야 합니다");
                }
                if seed.fract() != 0.0 || seed < 0.0 || seed > 9e15 {
                    return self.err("seed는 0 이상의 정수여야 합니다");
                }
                ASolve::SimStationary {
                    net, reward, warmup,
                    batches: batches as usize, batchlen, seed: seed as u64,
                }
            } else {
                return self.err("simulate는 transient 또는 stationary입니다");
            }
        } else if self.kw("sweep") {
            let kind_s;
            let net;
            let mut reward = None;
            if self.kw("stationary") {
                kind_s = "stationary".to_string();
                let (n, r) = self.parse_dotted()?;
                net = n;
                reward = Some(r);
            } else if self.kw("mtta") {
                kind_s = "mtta".to_string();
                let (n, _) = self.ident("'sweep mtta' 뒤 net 이름")?;
                net = n;
            } else {
                return self.err("sweep는 stationary 또는 mtta 대상만 가능합니다");
            }
            self.expect_kw("over")?;
            let (param, _) = self.ident("'over' 뒤 param 이름")?;
            let mut values = Vec::new();
            if self.kw("at") {
                if self.eat(&Tok::LBracket) {
                    loop {
                        values.push(self.parse_const()?);
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                    }
                    self.expect(Tok::RBracket, "']'")?;
                } else {
                    values.push(self.parse_const()?);
                }
            } else if self.kw("from") {
                let a = self.parse_const()?;
                self.expect_kw("to")?;
                let b = self.parse_const()?;
                self.expect_kw("step")?;
                let s = self.parse_const()?;
                if s <= 0.0 || b <= a {
                    return self.err("sweep from/to/step은 step > 0, to > from이어야 합니다");
                }
                let mut x = a;
                while x <= b + s * 1e-9 {
                    values.push(x);
                    x += s;
                }
            } else {
                return self.err("sweep 값은 'at [..]' 목록 또는 'from .. to .. step ..'으로 지정합니다");
            }
            if values.is_empty() {
                return self.err("sweep 값 목록이 비어 있습니다");
            }
            if values.len() > 400 {
                return self.err("sweep 지점이 너무 많습니다(상한 400)");
            }
            ASolve::Sweep { kind: kind_s, net, reward, param, values }
        } else {
            return self.err(
                "solve 종류는 transient / stationary / integral / mtta / invariants / reachability / matrices / sweep입니다",
            );
        };
        self.expect(Tok::Semi, "';'")?;
        Ok(s)
    }

    fn parse_dotted(&mut self) -> Result<(String, String), SyntaxError> {
        let (net, _) = self.ident("net 이름")?;
        self.expect(Tok::Dot, "'.'")?;
        let (reward, _) = self.ident("보상 이름")?;
        Ok((net, reward))
    }
}

// ---------------- 컴파일(이름 해결) ----------------

pub struct RewardDef {
    pub name: String,
    pub agg: Agg,
}

pub enum Agg {
    Prob(Expr),
    Mean(Expr),
}

pub struct CompiledNet {
    pub net: Net,
    pub rewards: Vec<RewardDef>,
}

#[derive(Debug)]
pub enum SolveSpec {
    Transient { net: usize, reward: usize, times: Vec<f64> },
    Stationary { net: usize, reward: usize },
    Integral { net: usize, reward: usize, from: f64, to: f64 },
    Mtta { net: usize },
    Invariants { net: usize },
    Reachability { net: usize },
    Matrices { net: usize },
    SimTransient { net: usize, reward: usize, times: Vec<f64>, reps: usize, seed: u64 },
    SimStationary { net: usize, reward: usize, warmup: f64, batches: usize, batchlen: f64, seed: u64 },
    Sweep {
        kind: &'static str, // "stationary" | "mtta"
        net: usize,
        reward: Option<usize>,
        param: String,
        values: Vec<f64>,
    },
}

pub struct Program {
    pub nets: Vec<CompiledNet>,
    pub solves: Vec<SolveSpec>,
}

fn resolve_expr(e: &AExpr, net: &mut Net, context_net_name: &str) -> Result<Expr, SyntaxError> {
    Ok(match e {
        AExpr::Num(v) => Expr::Num(*v),
        AExpr::Mark(name) => Expr::Mark(net.intern_place(name)),
        AExpr::RateOf(name) => {
            let idx = net
                .transition_id(name)
                .ok_or_else(|| SyntaxError { msg: format!("net {context_net_name}에 전이 {name}이(가) 없습니다"), line: 0, col: 0 })?;
            Expr::RateOf(idx)
        }
        AExpr::Ident(name) => {
            return Err(SyntaxError {
                msg: format!("식 안의 {name}을(를) 쓸 수 없습니다. param은 mean/rate 등 상수 자리에만 쓸 수 있습니다"),
                line: 0,
                col: 0,
            })
        }
        AExpr::Neg(a) => Expr::Neg(Box::new(resolve_expr(a, net, context_net_name)?)),
        AExpr::Add(a, b) => Expr::Add(Box::new(resolve_expr(a, net, context_net_name)?), Box::new(resolve_expr(b, net, context_net_name)?)),
        AExpr::Sub(a, b) => Expr::Sub(Box::new(resolve_expr(a, net, context_net_name)?), Box::new(resolve_expr(b, net, context_net_name)?)),
        AExpr::Mul(a, b) => Expr::Mul(Box::new(resolve_expr(a, net, context_net_name)?), Box::new(resolve_expr(b, net, context_net_name)?)),
        AExpr::Div(a, b) => Expr::Div(Box::new(resolve_expr(a, net, context_net_name)?), Box::new(resolve_expr(b, net, context_net_name)?)),
        AExpr::Cmp(op, a, b) => Expr::Cmp(*op, Box::new(resolve_expr(a, net, context_net_name)?), Box::new(resolve_expr(b, net, context_net_name)?)),
        AExpr::Logic(op, a, b) => Expr::Logic(*op, Box::new(resolve_expr(a, net, context_net_name)?), Box::new(resolve_expr(b, net, context_net_name)?)),
        AExpr::Call(name, args) => {
            let known = matches!(name.as_str(), "min" | "max" | "abs");
            if !known {
                return Err(SyntaxError { msg: format!("알 수 없는 함수 {name}"), line: 0, col: 0 });
            }
            let n_args = args.len();
            let static_name: &'static str = match (name.as_str(), n_args) {
                ("min", 2) => "min",
                ("max", 2) => "max",
                ("abs", 1) => "abs",
                _ => return Err(SyntaxError { msg: format!("함수 {name}의 인자 수가 틀립니다"), line: 0, col: 0 }),
            };
            let mut rargs = Vec::with_capacity(args.len());
            for a in args {
                rargs.push(resolve_expr(a, net, context_net_name)?);
            }
            Expr::Call(static_name, rargs)
        }
    })
}

/// AST를 실행 가능한 Program으로 바꾼다.
/// arc/보상/가드가 참조하는 장소는 이 시점에 자동 등록된다(초기 토큰 0).
pub fn compile(ast: Ast) -> Result<Program, SyntaxError> {
    let mut nets: Vec<CompiledNet> = Vec::new();
    for an in &ast.nets {
        let mut net = Net { name: an.name.clone(), places: Vec::new(), transitions: Vec::new(), init: Marking::new() };
        for (pname, tokens) in &an.places {
            let idx = net.intern_place(pname);
            net.init[idx] = *tokens;
        }
        for at in &an.trans {
            let ins = resolve_arcs(&at.ins, &mut net)?;
            let outs = resolve_arcs(&at.outs, &mut net)?;
            let inhs = resolve_arcs(&at.inhs, &mut net)?;
            let reads = resolve_arcs(&at.reads, &mut net)?;
            let guard = at
                .guard
                .as_ref()
                .map(|g| resolve_expr(g, &mut net, &an.name))
                .transpose()?;
            let mean = match (at.mean, at.rate) {
                (Some(m), _) => m,
                (None, Some(r)) => 1.0 / r,
                (None, None) => 1.0, // parse 단계에서 검사했으므로 도달하지 않는다
            };
            if net.transition_id(&at.name).is_some() {
                return Err(SyntaxError { msg: format!("전이 {}이(가) 두 번 정의되었습니다", at.name), line: at.line, col: 0 });
            }
            net.transitions.push(Transition {
                name: at.name.clone(),
                kind: at.kind,
                mean,
                rate_given: at.rate.is_some(),
                weight: at.weight,
                priority: at.priority,
                server: at.server,
                ins,
                outs,
                inhs,
                reads,
                guard,
            });
        }
        let mut rewards = Vec::new();
        for (rname, agg) in &an.rewards {
            let a = match agg {
                AAgg::Prob(e) => Agg::Prob(resolve_expr(e, &mut net, &an.name)?),
                AAgg::Mean(e) => Agg::Mean(resolve_expr(e, &mut net, &an.name)?),
            };
            rewards.push(RewardDef { name: rname.clone(), agg: a });
        }
        nets.push(CompiledNet { net, rewards });
    }

    let net_idx = |name: &str, line: u32| -> Result<usize, SyntaxError> {
        nets.iter()
            .position(|n| n.net.name == name)
            .ok_or_else(|| SyntaxError { msg: format!("정의되지 않은 net: {name}"), line, col: 0 })
    };
    let reward_idx = |ni: usize, name: &str| -> Result<usize, SyntaxError> {
        nets[ni]
            .rewards
            .iter()
            .position(|r| r.name == name)
            .ok_or_else(|| {
                SyntaxError {
                    msg: format!("net {}에 보상 {name}이(가) 없습니다", nets[ni].net.name),
                    line: 0,
                    col: 0,
                }
            })
    };

    let mut solves = Vec::new();
    for s in &ast.solves {
        solves.push(match s {
            ASolve::Transient { net, reward, times } => {
                let ni = net_idx(net, 0)?;
                SolveSpec::Transient { net: ni, reward: reward_idx(ni, reward)?, times: times.clone() }
            }
            ASolve::Stationary { net, reward } => {
                let ni = net_idx(net, 0)?;
                SolveSpec::Stationary { net: ni, reward: reward_idx(ni, reward)? }
            }
            ASolve::Integral { net, reward, from, to } => {
                let ni = net_idx(net, 0)?;
                SolveSpec::Integral { net: ni, reward: reward_idx(ni, reward)?, from: *from, to: *to }
            }
            ASolve::Mtta { net } => SolveSpec::Mtta { net: net_idx(net, 0)? },
            ASolve::Invariants { net } => SolveSpec::Invariants { net: net_idx(net, 0)? },
            ASolve::Reachability { net } => SolveSpec::Reachability { net: net_idx(net, 0)? },
            ASolve::Matrices { net } => SolveSpec::Matrices { net: net_idx(net, 0)? },
            ASolve::SimTransient { net, reward, times, reps, seed } => {
                let ni = net_idx(net, 0)?;
                SolveSpec::SimTransient {
                    net: ni,
                    reward: reward_idx(ni, reward)?,
                    times: times.clone(),
                    reps: *reps,
                    seed: *seed,
                }
            }
            ASolve::SimStationary { net, reward, warmup, batches, batchlen, seed } => {
                let ni = net_idx(net, 0)?;
                SolveSpec::SimStationary {
                    net: ni,
                    reward: reward_idx(ni, reward)?,
                    warmup: *warmup,
                    batches: *batches,
                    batchlen: *batchlen,
                    seed: *seed,
                }
            }
            ASolve::Sweep { kind, net, reward, param, values } => {
                let ni = net_idx(net, 0)?;
                let static_kind: &'static str = match kind.as_str() {
                    "stationary" => "stationary",
                    "mtta" => "mtta",
                    _ => return Err(SyntaxError { msg: "sweep 종류 오류".into(), line: 0, col: 0 }),
                };
                let ri = match reward {
                    Some(r) => Some(reward_idx(ni, r)?),
                    None => None,
                };
                SolveSpec::Sweep { kind: static_kind, net: ni, reward: ri, param: param.clone(), values: values.clone() }
            }
        });
    }
    Ok(Program { nets, solves })
}

fn resolve_arcs(list: &[(String, u32)], net: &mut Net) -> Result<Vec<ArcRef>, SyntaxError> {
    let mut out = Vec::with_capacity(list.len());
    for (name, mult) in list {
        let idx = net.intern_place(name);
        out.push((idx, *mult));
    }
    Ok(out)
}
