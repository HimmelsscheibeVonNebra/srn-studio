//! 해석: 과도(uniformization), 정상(GTH), 누적 보상 적분, 평균 흡수시간.

use crate::expr::EvalCtx;
use crate::lang::{Agg, RewardDef};
use crate::linalg;
use crate::model::{Marking, Net};
use crate::reach::{absorbing_states, Ctmc};

/// 보상 정의를 tangible 마킹별 즉시 보상 벡터로 바꾼다.
/// P{...}는 조건 지시함수, E{...}는 식 값 자체다.
pub fn reward_vector(
    net: &Net,
    reward: &RewardDef,
    markings: &[Marking],
) -> Result<Vec<f64>, String> {
    let expr = match &reward.agg {
        Agg::Prob(e) | Agg::Mean(e) => e,
    };
    let mut out = Vec::with_capacity(markings.len());
    for m in markings {
        let ctx = EvalCtx { net, marking: m };
        let v = expr
            .eval_num(&ctx)
            .map_err(|e| format!("보상 {} 평가 오류: {e}", reward.name))?;
        out.push(v);
    }
    Ok(out)
}

/// 과도 확률분포: uniformization(Jensen).
/// p(t) = Σ_k P(N(λt)=k) α P̃^k,  P̃ = I + Q/λ.
pub fn transient(ctmc: &Ctmc, t: f64, eps: f64) -> Result<Vec<f64>, String> {
    let n = ctmc.n();
    if n == 0 {
        return Ok(Vec::new());
    }
    if t == 0.0 {
        return Ok(ctmc.alpha.clone());
    }
    // λ = max_i(-q_ii): uniformization 비율. 0이면 전이가 없는 net이다.
    let lambda: f64 = ctmc
        .q
        .iter()
        .enumerate()
        .map(|(i, row)| -row[i])
        .fold(0.0_f64, f64::max);

    if lambda < 1e-300 {
        // 전이가 전혀 없는 net: 초기분포 그대로
        return Ok(ctmc.alpha.clone());
    }

    // p̃(0) = α, 매 단계 p̃ P̃
    let mut pk = ctmc.alpha.clone();
    let lt = lambda * t;
    let mut term = (-lt).exp();
    let mut acc: Vec<f64> = pk.iter().map(|&v| v * term).collect();
    let mut acc_norm: f64 = term;

    let mut k: u64 = 0;
    let mode = lt; // 포아송 분포의 최빈값 근처까지는 무조건 진행
    loop {
        k += 1;
        term *= lt / (k as f64);
        if term < 1e-300 {
            break;
        }
        // p̃ ← p̃ P̃,  P̃ = I + Q/λ (대각 성분 포함: 1 + q_ii/λ)
        let mut next = vec![0.0; n];
        for (i, &pi) in pk.iter().enumerate() {
            if pi == 0.0 {
                continue;
            }
            for (j, &qij) in ctmc.q[i].iter().enumerate() {
                next[j] += pi * (qij / lambda);
            }
            next[i] += pi; // I 성분
        }
        pk = next;
        let tn: f64 = pk.iter().map(|v| v.abs()).sum::<f64>() * term;
        for (a, &p) in acc.iter_mut().zip(pk.iter()) {
            *a += p * term;
        }
        acc_norm += term;
        if tn < eps * acc_norm.max(1e-300) && (k as f64) > mode {
            break;
        }
        if k > 5_000_000 {
            return Err("과도 해석 반복 횟수가 비정상적으로 큽니다. 시간 단위를 확인하세요".into());
        }
    }
    let s: f64 = acc.iter().sum();
    if s <= 0.0 || !s.is_finite() {
        return Err("과도 해석 정규화 실패".into());
    }
    for v in acc.iter_mut() {
        *v /= s;
    }
    Ok(acc)
}

/// 시각 보상의 기대값 곡선: v(t) = p(t)·r.
pub fn transient_reward(ctmc: &Ctmc, r: &[f64], t: f64, eps: f64) -> Result<f64, String> {
    let p = transient(ctmc, t, eps)?;
    Ok(p.iter().zip(r.iter()).map(|(&a, &b)| a * b).sum())
}

/// 누적 기대 보상 ∫₀ᵀ v(s) ds — 적응적 심프슨.
/// v는 지수함수의 합이라 충분히 매끄럽다.
pub fn reward_integral(ctmc: &Ctmc, r: &[f64], from: f64, to: f64, tol: f64) -> Result<f64, String> {
    let eps = 1e-12;
    let f = |t: f64| transient_reward(ctmc, r, t, eps).unwrap_or(0.0);
    let (fa, fm, fb) = (f(from), f((from + to) / 2.0), f(to));
    Ok(simpson(&f, from, to, fa, fm, fb, tol, 0))
}

fn simpson(
    f: &dyn Fn(f64) -> f64,
    a: f64,
    b: f64,
    fa: f64,
    fm: f64,
    fb: f64,
    tol: f64,
    depth: u32,
) -> f64 {
    let m = (a + b) / 2.0;
    let whole = (b - a) / 6.0 * (fa + 4.0 * fm + fb);
    let lm = (a + m) / 2.0;
    let rm = (m + b) / 2.0;
    let (flm, frm) = (f(lm), f(rm));
    let left = (m - a) / 6.0 * (fa + 4.0 * flm + fm);
    let right = (b - m) / 6.0 * (fm + 4.0 * frm + fb);
    if depth >= 40 || ((left + right - whole).abs() < 15.0 * tol) {
        return left + right + (left + right - whole) / 15.0;
    }
    simpson(f, a, m, fa, flm, fm, tol / 2.0, depth + 1)
        + simpson(f, m, b, fm, frm, fb, tol / 2.0, depth + 1)
}

/// 정상상태 보상 기대값.
/// - 에르고딕: GTH로 정상분포 π.
/// - 흡수 상태가 있으면: 초기분포 기준 극한분포 lim p(t) (흡수 확률)로 계산한다.
///   수업에서 "정상상태"로 읽는 값은 이 극한값이다.
pub fn stationary_reward(ctmc: &Ctmc, r: &[f64]) -> Result<f64, String> {
    let pi = stationary_distribution(ctmc)?;
    Ok(pi.iter().zip(r.iter()).map(|(&a, &b)| a * b).sum())
}

/// 정상(극한)분포. 모든 상태가 유동적이면 GTH, 아니면 흡수확률 기반 극한분포.
pub fn stationary_distribution(ctmc: &Ctmc) -> Result<Vec<f64>, String> {
    let absorbing: Vec<usize> = (0..ctmc.n())
        .filter(|&i| ctmc.q[i][i].abs() < 1e-12)
        .collect();
    if absorbing.is_empty() {
        return linalg::gth_stationary(&ctmc.q);
    }
    // 극한분포: 일시 상태 집합 T, 흡수 상태 집합 A에 대해
    //   -Q_TT X = Q_TA  (X[i][j] = T의 i에서 A의 j로 결국 흡수될 확률)
    //   π_j = α_j + Σ_i α_i X_ij  (j ∈ A), π_i = 0 (i ∈ T)
    let n = ctmc.n();
    let is_abs = |i: usize| ctmc.q[i][i].abs() < 1e-12;
    let t_idx: Vec<usize> = (0..n).filter(|&i| !is_abs(i)).collect();
    let mut pi = vec![0.0_f64; n];
    for &j in &absorbing {
        pi[j] = ctmc.alpha[j];
    }
    if t_idx.is_empty() {
        return Ok(pi);
    }
    let nt = t_idx.len();
    let na = absorbing.len();
    let mut m: Vec<Vec<f64>> = vec![vec![0.0; nt]; nt];
    let mut rhs: Vec<Vec<f64>> = vec![vec![0.0; nt]; na];
    for (i, &si) in t_idx.iter().enumerate() {
        for (j2, &sj) in t_idx.iter().enumerate() {
            m[i][j2] = -ctmc.q[si][sj];
        }
    }
    for (j2, &sa) in absorbing.iter().enumerate() {
        for (i, &si) in t_idx.iter().enumerate() {
            rhs[j2][i] = ctmc.q[si][sa];
        }
    }
    let sols = linalg::gaussian_solve_multi(&mut m, &mut rhs)
        .map_err(|e| format!("흡수 확률 계산 실패: {e}"))?;
    for (j2, &sa) in absorbing.iter().enumerate() {
        for (i, &si) in t_idx.iter().enumerate() {
            pi[sa] += ctmc.alpha[si] * sols[j2][i];
        }
    }
    let s: f64 = pi.iter().sum();
    if s <= 0.0 || !s.is_finite() {
        return Err("극한분포를 정규화할 수 없습니다".into());
    }
    for v in pi.iter_mut() {
        *v /= s;
    }
    Ok(pi)
}

/// 평균 흡수시간(MTTA): 초기분포 기준.
/// 일시 상태 부분의 -Q_TT τ = 1 을 푼다.
pub fn mtta(ctmc: &Ctmc) -> Result<f64, String> {
    let absorbing = absorbing_states(ctmc);
    if absorbing.is_empty() {
        return Err("흡수 상태가 없습니다. 이 net은 에르고딕입니다(정상상태 해석을 쓰세요)".into());
    }
    let n = ctmc.n();
    let is_abs = |i: usize| ctmc.q[i][i].abs() < 1e-12;
    let transient_idx: Vec<usize> = (0..n).filter(|&i| !is_abs(i)).collect();
    if transient_idx.is_empty() {
        return Ok(0.0); // 이미 흡수 상태에서 시작
    }
    let nt = transient_idx.len();
    let mut a: Vec<Vec<f64>> = vec![vec![0.0; nt]; nt];
    let mut b = vec![1.0; nt];
    for (i, &si) in transient_idx.iter().enumerate() {
        for (j, &sj) in transient_idx.iter().enumerate() {
            a[i][j] = -ctmc.q[si][sj];
        }
    }
    let tau = linalg::gaussian_solve(&mut a, &mut b)?;
    let mut v = 0.0;
    for (k, &si) in transient_idx.iter().enumerate() {
        v += ctmc.alpha[si] * tau[k];
    }
    let abs_mass: f64 = ctmc
        .alpha
        .iter()
        .enumerate()
        .filter(|(i, _)| is_abs(*i))
        .map(|(_, &p)| p)
        .sum();
    if abs_mass > 1e-9 {
        return Err(format!(
            "초기 마킹이 이미 흡수 상태에 확률 {abs_mass}로 있습니다. MTTA가 정의되지 않습니다"
        ));
    }
    Ok(v)
}
