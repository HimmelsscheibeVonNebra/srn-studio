//! 이산사건 시뮬레이션(DES) — 트라젝토리 표본으로 보상을 추정한다.
//!
//! - 과도(transient): 독립 반복 실행. 각 시점 t에서 보상의 표본평균과
//!   t-분포(자유도 reps−1) 95% 신뢰구간 반폭을 돌려준다.
//! - 정상상태(stationary): 한 긴 실행에서 warm-up 구간을 버리고
//!   batch means(구간 시간평균들)로 신뢰구간을 만든다.
//!
//! 확률변수: xoshiro256++(외부 크레이트 없음), 지수분포는 역변환.
//! seed를 고정하면 결과는 결정론적으로 재현된다.

use crate::expr::EvalCtx;
use crate::model::{Marking, Net};
use crate::semantics;
use crate::lang::RewardDef;

// ---------------- RNG ----------------

#[derive(Clone)]
pub struct Xoshiro {
    s: [u64; 4],
}

fn splitmix64(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

impl Xoshiro {
    pub fn new(seed: u64) -> Self {
        let mut x = seed;
        Xoshiro { s: [splitmix64(&mut x), splitmix64(&mut x), splitmix64(&mut x), splitmix64(&mut x)] }
    }

    fn next_u64(&mut self) -> u64 {
        let result = self.s[0].wrapping_add(self.s[3]).rotate_left(23).wrapping_add(self.s[0]);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// [0,1) 균등분포.
    fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// 지수분포 Exp(rate) — 역변환. u∈[0,1)이므로 1-u∈(0,1] (log 안전).
    fn exponential(&mut self, rate: f64) -> f64 {
        let u = self.next_f64();
        -(1.0 - u).ln() / rate
    }

    /// 가중치 비례 선택(누적 확률 탐색).
    fn pick_weighted(&mut self, weights: &[f64], total: f64) -> usize {
        let x = self.next_f64() * total;
        let mut acc = 0.0;
        for (i, &w) in weights.iter().enumerate() {
            acc += w;
            if x < acc {
                return i;
            }
        }
        weights.len() - 1
    }
}

// ---------------- 시뮬레이터 ----------------

const MAX_IMMEDIATE_STEPS: usize = 1_000_000;

fn reward_expr<'a>(r: &'a RewardDef) -> &'a crate::expr::Expr {
    match &r.agg {
        crate::lang::Agg::Prob(e) | crate::lang::Agg::Mean(e) => e,
    }
}

fn reward_at(net: &Net, r: &RewardDef, m: &Marking) -> f64 {
    let ctx = EvalCtx { net, marking: m };
    reward_expr(r).eval_num(&ctx).unwrap_or(0.0)
}

/// immediate 전이를 최고 우선순위·가중치 비례로 모두 처리해 tangible 마킹으로.
fn settle_immediates(net: &Net, marking: &mut Marking, rng: &mut Xoshiro) -> Result<(), String> {
    for _ in 0..MAX_IMMEDIATE_STEPS {
        let group = semantics::enabled_immediate_max_priority(net, marking);
        if group.is_empty() {
            return Ok(());
        }
        let weights: Vec<f64> = group.iter().map(|&t| net.transitions[t].weight).collect();
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            return Err("immediate 전이 가중치 합이 0 이하입니다".into());
        }
        let pick = group[rng.pick_weighted(&weights, total)];
        *marking = semantics::fire(net, pick, marking);
    }
    Err("immediate 전이가 순환합니다(100만 단계 초과)".into())
}

/// 다음 timed 사건: (전이 인덱스, Δt). 활성 timed가 없으면 None(흡수).
fn next_timed_event(net: &Net, marking: &Marking, rng: &mut Xoshiro) -> Option<(usize, f64)> {
    let mut idxs = Vec::new();
    let mut rates = Vec::new();
    for i in 0..net.transitions.len() {
        let r = semantics::rate(net, i, marking);
        if r > 0.0 {
            idxs.push(i);
            rates.push(r);
        }
    }
    let total: f64 = rates.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let dt = rng.exponential(total);
    let k = rng.pick_weighted(&rates, total);
    Some((idxs[k], dt))
}

/// t-분포 97.5% 분위수(자유도 1..30 표, 이후 정규근사 1.96).
fn t975(df: usize) -> f64 {
    const T: [f64; 30] = [
        12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228,
        2.201, 2.179, 2.160, 2.145, 2.131, 2.120, 2.110, 2.101, 2.093, 2.086,
        2.080, 2.074, 2.069, 2.064, 2.060, 2.056, 2.052, 2.048, 2.045, 2.042,
    ];
    if df == 0 {
        return 12.706;
    }
    if df <= 30 {
        T[df - 1]
    } else {
        1.96
    }
}

fn mean_and_half_width(samples: &[f64]) -> (f64, f64) {
    let n = samples.len() as f64;
    let mean = samples.iter().sum::<f64>() / n;
    if samples.len() < 2 {
        return (mean, 0.0);
    }
    let var = samples.iter().map(|&x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1.0);
    let hw = t975(samples.len() - 1) * (var / n).sqrt();
    (mean, hw)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SimPoint {
    pub t: f64,
    pub mean: f64,
    /// 95% 신뢰구간 반폭.
    pub hw: f64,
}

/// 과도 시뮬레이션: 독립 반복 실행으로 각 시점의 E[reward] 추정.
/// times는 오름차순으로 실행하고, 결과는 정렬된 순서로 돌려준다.
pub fn simulate_transient(
    net: &Net,
    reward: &RewardDef,
    times: &[f64],
    reps: usize,
    seed: u64,
) -> Result<Vec<SimPoint>, String> {
    if reps < 2 {
        return Err("신뢰구간을 위해 reps는 2 이상이어야 합니다".into());
    }
    if times.is_empty() {
        return Err("시점 목록이 비어 있습니다".into());
    }
    let mut order: Vec<usize> = (0..times.len()).collect();
    order.sort_by(|&a, &b| times[a].partial_cmp(&times[b]).unwrap());

    let mut samples: Vec<Vec<f64>> = vec![Vec::with_capacity(reps); times.len()];
    for rep in 0..reps {
        let mut rng = Xoshiro::new(seed.wrapping_add(rep as u64));
        let mut marking = net.init.clone();
        settle_immediates(net, &mut marking, &mut rng)?;
        let mut t = 0.0;
        let mut absorbed = false;
        let mut k = 0usize;
        while k < order.len() {
            let target = times[order[k]];
            if !absorbed {
                loop {
                    match next_timed_event(net, &marking, &mut rng) {
                        None => {
                            absorbed = true; // 흡수: 이후 모든 시점에서 현재 마킹 유지
                            break;
                        }
                        Some((ti, dt)) => {
                            if t + dt > target {
                                t = target;
                                break;
                            }
                            t += dt;
                            marking = semantics::fire(net, ti, &marking);
                            settle_immediates(net, &mut marking, &mut rng)?;
                        }
                    }
                }
            }
            // 같은 시점이 여러 개면 모두 기록한다.
            while k < order.len() && times[order[k]] == target {
                samples[order[k]].push(reward_at(net, reward, &marking));
                k += 1;
            }
        }
    }
    Ok(order
        .iter()
        .map(|&i| {
            let (mean, hw) = mean_and_half_width(&samples[i]);
            SimPoint { t: times[i], mean, hw }
        })
        .collect())
}

/// 정상상태 시뮬레이션: warm-up 제거 + batch means.
pub fn simulate_stationary(
    net: &Net,
    reward: &RewardDef,
    warmup: f64,
    batches: usize,
    batchlen: f64,
    seed: u64,
) -> Result<(f64, f64), String> {
    if batches < 2 {
        return Err("batch means를 위해 batches는 2 이상이어야 합니다".into());
    }
    if batchlen <= 0.0 || warmup < 0.0 {
        return Err("warmup ≥ 0, batchlen > 0이어야 합니다".into());
    }
    let mut rng = Xoshiro::new(seed);
    let mut marking = net.init.clone();
    settle_immediates(net, &mut marking, &mut rng)?;
    let mut t = 0.0;
    let mut r = reward_at(net, reward, &marking);

    // 목표시간까지 진행(적분 없음) — warm-up 구간은 버린다.
    while t < warmup {
        match next_timed_event(net, &marking, &mut rng) {
            None => break, // 흡수: 이후 보상 그대로
            Some((ti, dt)) => {
                if t + dt >= warmup {
                    t = warmup;
                    break;
                }
                t += dt;
                marking = semantics::fire(net, ti, &marking);
                settle_immediates(net, &mut marking, &mut rng)?;
                r = reward_at(net, reward, &marking);
            }
        }
    }

    let mut batch_means = Vec::with_capacity(batches);
    for b in 0..batches {
        let end = warmup + (b + 1) as f64 * batchlen;
        let mut area = 0.0;
        let mut last = t;
        loop {
            match next_timed_event(net, &marking, &mut rng) {
                None => {
                    // 흡수: 배치 나머지 전체가 현재 보상
                    area += r * (end - last);
                    t = end;
                    break;
                }
                Some((ti, dt)) => {
                    if t + dt >= end {
                        area += r * (end - last);
                        t = end;
                        break;
                    }
                    t += dt;
                    area += r * (t - last);
                    last = t;
                    marking = semantics::fire(net, ti, &marking);
                    settle_immediates(net, &mut marking, &mut rng)?;
                    r = reward_at(net, reward, &marking);
                }
            }
        }
        batch_means.push(area / batchlen);
    }
    let (mean, hw) = mean_and_half_width(&batch_means);
    Ok((mean, hw))
}
