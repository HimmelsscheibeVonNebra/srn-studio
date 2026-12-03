//! srn-core — SPN/SRN 모델링·해석 엔진.
//!
//! 공개 표준 알고리즘만을 사용한 clean-room 구현이다:
//! - 도달 가능 그래프 탐색과 vanishing 상태 제거(Marsan 등의 SPN 접근)
//! - 정상상태: GTH(Grassmann–Taksar–Heyman)
//! - 과도해석: uniformization(Jensen) — Fox-Glynn 없이 항 급감 소멸 기준으로 자름
//! - 누적 보상: 적응적 심프슨
//! - 평균 흡수시간: 선형 연립방정식
//! - P-불변량: Martinez-Silva
//! - 시뮬레이션: 이산사건(xoshiro256++ RNG, 반복 실행·batch means 신뢰구간)

pub mod analysis;
pub mod expr;
pub mod lang;
pub mod linalg;
pub mod model;
pub mod program;
pub mod reach;
pub mod semantics;
pub mod sim;
pub mod structs;

pub use program::{run_program, Output};
