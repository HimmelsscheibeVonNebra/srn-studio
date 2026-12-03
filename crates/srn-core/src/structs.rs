//! 구조 해석: 입·출력·incidence 행렬과 P-불변량(보존 법칙).

use crate::model::Net;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Matrices {
    /// 행 = 장소, 열 = 전이. pre[p][t] = 입력 arc 다중성.
    pub pre: Vec<Vec<i64>>,
    /// post[p][t] = 출력 arc 다중성.
    pub post: Vec<Vec<i64>>,
    /// incidence = post - pre.
    pub incidence: Vec<Vec<i64>>,
}

pub fn matrices(net: &Net) -> Matrices {
    let np = net.places.len();
    let nt = net.transitions.len();
    let mut pre = vec![vec![0i64; nt]; np];
    let mut post = vec![vec![0i64; nt]; np];
    for (ti, t) in net.transitions.iter().enumerate() {
        for &(p, m) in &t.ins {
            pre[p][ti] += m as i64;
        }
        for &(p, m) in &t.outs {
            post[p][ti] += m as i64;
        }
        // read arc는 소비하지 않으므로 pre와 post에 동시에 더해
        // incidence(C = Post − Pre)에 기여하지 않는다.
        for &(p, m) in &t.reads {
            pre[p][ti] += m as i64;
            post[p][ti] += m as i64;
        }
    }
    let incidence = (0..np)
        .map(|p| (0..nt).map(|t| post[p][t] - pre[p][t]).collect())
        .collect();
    Matrices { pre, post, incidence }
}

#[derive(Debug, Clone, Serialize)]
pub struct Invariant {
    /// (장소 이름, 계수) — 계수가 0인 장소는 제외.
    pub places: Vec<(String, i64)>,
    /// 초기 마킹에서의 값. 도달 가능 마킹 전체에서 동일해야 보존된다.
    pub initial_value: i64,
}

/// 최소 P-불변량을 Martinez-Silva 알고리즘으로 구한다.
/// x ≥ 0 (정수), x^T · C = 0 를 만족하는 서포트 최소 벡터들.
pub fn p_invariants(net: &Net) -> Vec<Invariant> {
    let mats = matrices(net);
    let np = net.places.len();
    let nt = net.transitions.len();

    // 각 행 = [단위벡터(장소) | incidence 행]. i64로 스케일 보존.
    let mut rows: Vec<Vec<i64>> = Vec::with_capacity(np);
    for p in 0..np {
        let mut r = vec![0i64; np + nt];
        r[p] = 1;
        for t in 0..nt {
            r[np + t] = mats.incidence[p][t];
        }
        rows.push(r);
    }

    for t in 0..nt {
        let mut positive: Vec<usize> = Vec::new();
        let mut negative: Vec<usize> = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            match r[np + t].cmp(&0) {
                std::cmp::Ordering::Greater => positive.push(i),
                std::cmp::Ordering::Less => negative.push(i),
                std::cmp::Ordering::Equal => {}
            }
        }
        let mut combined: Vec<Vec<i64>> = Vec::new();
        for &i in &positive {
            for &j in &negative {
                let a = rows[i][np + t].unsigned_abs();
                let b = rows[j][np + t].unsigned_abs();
                let mut r: Vec<i64> = rows[i]
                    .iter()
                    .zip(rows[j].iter())
                    .map(|(&x, &y)| x * (b as i64) + y * (a as i64))
                    .collect();
                let g = gcd_all(&r);
                if g > 1 {
                    for v in r.iter_mut() {
                        *v /= g;
                    }
                }
                // t열은 정확히 0이 된다(부호 반대 조합).
                r[np + t] = 0;
                combined.push(r);
            }
        }
        // t열이 0이 아닌 기존 행은 제거하고 조합으로 대체한다.
        let mut keep: Vec<Vec<i64>> = rows
            .into_iter()
            .enumerate()
            .filter(|(i, r)| r[np + t] == 0 && !positive.contains(&i) && !negative.contains(&i))
            .map(|(_, r)| r)
            .collect();
        keep.append(&mut combined);
        rows = dedup_rows(keep);
    }

    // 남은 행의 장소 부분이 불변량이다.
    let mut out = Vec::new();
    for r in rows {
        let places: Vec<(String, i64)> = (0..np)
            .filter(|&p| r[p] != 0)
            .map(|p| (net.places[p].name.clone(), r[p]))
            .collect();
        if places.is_empty() {
            continue;
        }
        let value: i64 = places.iter().map(|(n, c)| {
            let p = net.place_id(n).unwrap();
            c * net.init[p] as i64
        }).sum();
        out.push(Invariant { places, initial_value: value });
    }
    out.sort_by(|a, b| b.places.len().cmp(&a.places.len()));
    out
}

fn gcd_all(v: &[i64]) -> i64 {
    v.iter().fold(0i64, |g, &x| gcd(g, x.unsigned_abs() as i64))
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.abs()
}

fn dedup_rows(rows: Vec<Vec<i64>>) -> Vec<Vec<i64>> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for r in rows {
        if seen.insert(r.clone()) {
            out.push(r);
        }
    }
    out
}
