//! 발화 의미론: 활성 판정, 활성 차수, 전이율, 발화.

use crate::model::{Marking, Net, ServerSem, TKind};

/// 전이 t가 마킹 m에서 활성인가.
/// 입력 arc는 토큰이 충분해야 하고, inhibitor arc는 지정 다중성 미만이어야 하며,
/// read arc는 토큰이 충분해야 하며(소비하지 않음), guard가 있으면 참이어야 한다.
pub fn enabled(net: &Net, t: usize, m: &Marking) -> bool {
    let tr = &net.transitions[t];
    for &(p, mult) in &tr.ins {
        if m[p] < mult {
            return false;
        }
    }
    for &(p, mult) in &tr.reads {
        if m[p] < mult {
            return false;
        }
    }
    for &(p, mult) in &tr.inhs {
        if m[p] >= mult {
            return false;
        }
    }
    if let Some(g) = &tr.guard {
        let ctx = crate::expr::EvalCtx { net, marking: m };
        match g.eval(&ctx) {
            Ok(crate::expr::Value::Bool(b)) => {
                if !b {
                    return false;
                }
            }
            Ok(crate::expr::Value::Num(_)) => return false,
            Err(_) => return false,
        }
    }
    true
}

/// 활성 차수: infinite-server 전이율 계산에 쓴다.
/// min over 입력 arc of floor(m[p] / mult).
pub fn enabling_degree(net: &Net, t: usize, m: &Marking) -> usize {
    if !enabled(net, t, m) {
        return 0;
    }
    let tr = &net.transitions[t];
    let mut k = usize::MAX;
    for &(p, mult) in &tr.ins {
        k = k.min((m[p] / mult) as usize);
    }
    if k == usize::MAX {
        k = 1; // 입력 arc가 없으면 (소스 전이) 차수 1
    }
    k
}

/// timed 전이의 현재 전이율.
pub fn rate(net: &Net, t: usize, m: &Marking) -> f64 {
    let tr = &net.transitions[t];
    if tr.kind != TKind::Timed || !enabled(net, t, m) {
        return 0.0;
    }
    let base = net.timed_rate(tr);
    match tr.server {
        ServerSem::Single => base,
        ServerSem::Infinite => base * enabling_degree(net, t, m) as f64,
    }
}

/// 전이를 발화시킨 새 마킹. 활성이라고 가정한다.
pub fn fire(net: &Net, t: usize, m: &Marking) -> Marking {
    let tr = &net.transitions[t];
    let mut next = m.clone();
    for &(p, mult) in &tr.ins {
        next[p] -= mult;
    }
    for &(p, mult) in &tr.outs {
        next[p] += mult;
    }
    next
}

/// 마킹에서 활성인 immediate 전이 중 최고 우선순위 그룹.
/// 비어 있으면 이 마킹은 tangible이다.
pub fn enabled_immediate_max_priority(net: &Net, m: &Marking) -> Vec<usize> {
    let mut best: Option<i64> = None;
    let mut group = Vec::new();
    for (i, tr) in net.transitions.iter().enumerate() {
        if tr.kind != TKind::Immediate || !enabled(net, i, m) {
            continue;
        }
        match best {
            None => {
                best = Some(tr.priority);
                group.push(i);
            }
            Some(p) if tr.priority > p => {
                best = Some(tr.priority);
                group.clear();
                group.push(i);
            }
            Some(p) if tr.priority == p => group.push(i),
            _ => {}
        }
    }
    group
}

/// 활성인 timed 전이 (인덱스, 전이율) 목록. immediate가 하나라도 활성이면 비어 있다.
pub fn enabled_timed(net: &Net, m: &Marking) -> Vec<(usize, f64)> {
    if !enabled_immediate_max_priority(net, m).is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..net.transitions.len() {
        let r = rate(net, i, m);
        if r > 0.0 {
            out.push((i, r));
        }
    }
    out
}
