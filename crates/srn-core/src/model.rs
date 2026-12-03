//! Petri net 모델의 자료구조.
//!
//! 장소(place)와 전이(transition), 세 종류의 arc, 초기 마킹으로 구성된
//! SPN/Stochastic Reward Net을 표현한다. 인덱스는 벡터 위치와 일치한다.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Place {
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TKind {
    Timed,
    Immediate,
}

/// timed 전이의 서버 의미론.
/// - `Single`: 활성이면 항상 rate = 1/mean
/// - `Infinite`: rate = (활성 차수) × 1/mean — 예: 작동 장비 n대가 각자 독립적으로 고장나는 경우
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerSem {
    Single,
    Infinite,
}

pub type ArcRef = (usize, u32); // (place index, multiplicity)

#[derive(Debug, Clone)]
pub struct Transition {
    pub name: String,
    pub kind: TKind,
    /// timed: 평균 지연(지수분포). rate = 1/mean.
    pub mean: f64,
    /// DSL에서 rate로 지정되었는지(재직렬화 때 mean 대신 rate로 쓴다).
    pub rate_given: bool,
    /// immediate: 분기 가중치.
    pub weight: f64,
    /// immediate: 우선순위(클수록 먼저).
    pub priority: i64,
    pub server: ServerSem,
    pub ins: Vec<ArcRef>,
    pub outs: Vec<ArcRef>,
    pub inhs: Vec<ArcRef>,
    /// read arc: 활성 조건만 검사하고 토큰을 옮기지 않는다(테스트 arc).
    pub reads: Vec<ArcRef>,
    pub guard: Option<crate::expr::Expr>,
}

pub type Marking = Vec<u32>;

#[derive(Debug, Clone)]
pub struct Net {
    pub name: String,
    pub places: Vec<Place>,
    pub transitions: Vec<Transition>,
    pub init: Marking,
}

impl Net {
    pub fn place_id(&self, name: &str) -> Option<usize> {
        self.places.iter().position(|p| p.name == name)
    }

    pub fn transition_id(&self, name: &str) -> Option<usize> {
        self.transitions.iter().position(|t| t.name == name)
    }

    /// DSL은 장소를 먼저 만들지 않아도 전이에서 참조할 수 있게 한다.
    /// 파서가 이 메서드로 장소를 등록한다.
    pub fn intern_place(&mut self, name: &str) -> usize {
        if let Some(i) = self.place_id(name) {
            return i;
        }
        self.places.push(Place { name: name.to_string() });
        self.init.push(0);
        self.places.len() - 1
    }

    pub fn timed_rate(&self, t: &Transition) -> f64 {
        match t.kind {
            TKind::Timed => 1.0 / t.mean,
            TKind::Immediate => 0.0,
        }
    }
}
