//! 도달 가능 그래프(reachability graph) 생성과 vanishing 상태 제거를 통한
//! tangible CTMC 생성행렬 구성.

use crate::model::{Marking, Net, TKind};
use crate::semantics;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    Timed,
    Immediate,
}

/// 도달 가능 그래프. 발화 가능한 전이로 연결된 마킹 전체와
/// 각 간선의 종류(timed=전이율, immediate=가중치)를 담는다.
pub struct ReachGraph {
    pub markings: Vec<Marking>,
    /// from -> [(to, kind, rate 또는 weight, transition index)]
    pub edges: Vec<Vec<(usize, EdgeKind, f64, usize)>>,
    pub initial: usize,
    pub tangible_orig: Vec<usize>,
    pub vanishing_orig: Vec<usize>,
}

/// vanishing 제거까지 마친 해석용 CTMC.
pub struct Ctmc {
    /// tangible 상태의 (압축 인덱스 -> 원래 RG 인덱스)
    pub state_rg: Vec<usize>,
    /// 압축 인덱스의 마킹 (markings[orig]와 동일)
    pub markings: Vec<Marking>,
    /// 생성행렬 Q (행 합 0)
    pub q: Vec<Vec<f64>>,
    /// 초기분포 (압축 인덱스 공간)
    pub alpha: Vec<f64>,
}

impl Ctmc {
    pub fn n(&self) -> usize {
        self.q.len()
    }
}

const MAX_STATES: usize = 200_000;

/// 초기 마킹에서 BFS로 도달 가능 그래프를 만든다.
pub fn reachability(net: &Net) -> Result<ReachGraph, String> {
    let mut index: HashMap<Marking, usize> = HashMap::new();
    let mut markings: Vec<Marking> = Vec::new();
    let mut edges: Vec<Vec<(usize, EdgeKind, f64, usize)>> = Vec::new();

    markings.push(net.init.clone());
    index.insert(net.init.clone(), 0);
    edges.push(Vec::new());

    let mut head = 0usize;
    while head < markings.len() {
        let m = markings[head].clone();
        let mut local: Vec<(usize, EdgeKind, f64, usize)> = Vec::new();
        let intern = |index: &mut HashMap<Marking, usize>,
                          markings: &mut Vec<Marking>,
                          edges: &mut Vec<Vec<(usize, EdgeKind, f64, usize)>>,
                          next: Marking|
         -> Result<usize, String> {
            if let Some(&i) = index.get(&next) {
                return Ok(i);
            }
            if markings.len() >= MAX_STATES {
                return Err(format!(
                    "도달 가능 상태가 {MAX_STATES}개를 넘었습니다. 모델이 무한히 확장되는지 확인하세요"
                ));
            }
            let i = markings.len();
            markings.push(next.clone());
            edges.push(Vec::new());
            index.insert(next, i);
            Ok(i)
        };

        let imm = semantics::enabled_immediate_max_priority(net, &m);
        if imm.is_empty() {
            for (ti, r) in semantics::enabled_timed(net, &m) {
                if r <= 0.0 {
                    continue;
                }
                let next = semantics::fire(net, ti, &m);
                let j = intern(&mut index, &mut markings, &mut edges, next)?;
                local.push((j, EdgeKind::Timed, r, ti));
            }
        } else {
            let total: f64 = imm.iter().map(|&ti| net.transitions[ti].weight).sum();
            if total <= 0.0 {
                return Err(format!(
                    "마킹 {m:?}에서 immediate 전이 가중치 합이 0 이하입니다"
                ));
            }
            for ti in imm {
                let next = semantics::fire(net, ti, &m);
                let j = intern(&mut index, &mut markings, &mut edges, next)?;
                let w = net.transitions[ti].weight / total;
                local.push((j, EdgeKind::Immediate, w, ti));
            }
        }
        edges[head] = local;
        head += 1;
    }

    let mut tangible_orig = Vec::new();
    let mut vanishing_orig = Vec::new();
    for (i, e) in edges.iter().enumerate() {
        if e.iter().any(|x| x.1 == EdgeKind::Immediate) {
            vanishing_orig.push(i);
        } else {
            tangible_orig.push(i);
        }
    }
    Ok(ReachGraph { markings, edges, initial: 0, tangible_orig, vanishing_orig })
}

/// vanishing 상태를 제거해 tangible CTMC를 만든다.
pub fn eliminate_vanishing(rg: &ReachGraph) -> Result<Ctmc, String> {
    let n_all = rg.markings.len();
    let mut compact_of: Vec<Option<usize>> = vec![None; n_all];
    for (k, &orig) in rg.tangible_orig.iter().enumerate() {
        compact_of[orig] = Some(k);
    }
    let n = rg.tangible_orig.len();
    if n == 0 {
        return Err("tangible 상태가 없습니다. immediate 전이만으로 구성된 net입니다".into());
    }
    let nv = rg.vanishing_orig.len();

    // D[vi][k] = vanishing 상태 vi에서 immediate 사슬을 거쳐 tangible k에
    // 도달할 확률. (I - A) D = B 를 한 번에 푼다.
    let d: Vec<Vec<f64>> = if nv > 0 {
        let mut a: Vec<Vec<f64>> = vec![vec![0.0; nv]; nv];
        let mut b: Vec<Vec<f64>> = vec![vec![0.0; n]; nv];
        for (vi, &orig) in rg.vanishing_orig.iter().enumerate() {
            for &(dst, kind, w, _t) in &rg.edges[orig] {
                debug_assert_eq!(kind, EdgeKind::Immediate);
                match compact_of[dst] {
                    Some(k) => b[vi][k] += w,
                    None => {
                        let vj = rg.vanishing_orig.iter().position(|&x| x == dst).unwrap();
                        a[vi][vj] += w;
                    }
                }
            }
        }
        let mut m = vec![vec![0.0_f64; nv]; nv];
        for i in 0..nv {
            for j in 0..nv {
                m[i][j] = -a[i][j];
            }
            m[i][i] += 1.0;
        }
        // 우변을 tangible 상태별(길이 nv) 벡터로 전치해 넘긴다.
        let mut rhs: Vec<Vec<f64>> = (0..n).map(|k| (0..nv).map(|vi| b[vi][k]).collect()).collect();
        let sols = crate::linalg::gaussian_solve_multi(&mut m, &mut rhs)
            .map_err(|e| format!("vanishing 제거 실패({e}): immediate 전이가 확률을 잃는 사이클이 있을 수 있습니다"))?;
        // sols[k][vi] = vanishing vi → tangible k 도달확률. d[vi][k]로 되돌린다.
        (0..nv)
            .map(|vi| (0..n).map(|k| sols[k][vi]).collect::<Vec<f64>>())
            .collect()
    } else {
        Vec::new()
    };

    // 생성행렬 조립
    let mut q = vec![vec![0.0_f64; n]; n];
    for (i, &torig) in rg.tangible_orig.iter().enumerate() {
        for &(dst, kind, w, _t) in &rg.edges[torig] {
            debug_assert_eq!(kind, EdgeKind::Timed);
            match compact_of[dst] {
                Some(j) => {
                    if j != i {
                        q[i][j] += w;
                    }
                    // 자기루프 timed 전이는 대각합으로 상쇄된다.
                }
                None => {
                    let vi = rg.vanishing_orig.iter().position(|&x| x == dst).unwrap();
                    for j in 0..n {
                        if j != i {
                            q[i][j] += w * d[vi][j];
                        }
                    }
                }
            }
        }
        let off: f64 = q[i].iter().sum();
        q[i][i] = -off;
    }

    // 초기분포
    let mut alpha = vec![0.0_f64; n];
    match compact_of[rg.initial] {
        Some(k) => alpha[k] = 1.0,
        None => {
            let vi = rg.vanishing_orig.iter().position(|&x| x == rg.initial).unwrap();
            let leak: f64 = d[vi].iter().sum();
            if leak < 1.0 - 1e-9 {
                return Err(format!(
                    "초기 vanishing 마킹에서 확률 {leak}만이 tangible 상태에 도달합니다. immediate 사이클을 확인하세요"
                ));
            }
            alpha = d[vi].clone();
        }
    }

    Ok(Ctmc {
        state_rg: rg.tangible_orig.clone(),
        markings: rg.tangible_orig.iter().map(|&i| rg.markings[i].clone()).collect(),
        q,
        alpha,
    })
}

/// 흡수 상태(외출 전이율 0) 인덱스 목록.
pub fn absorbing_states(ctmc: &Ctmc) -> Vec<usize> {
    (0..ctmc.n())
        .filter(|&i| ctmc.q[i][i].abs() < 1e-12)
        .collect()
}

/// 즉시 전이가 하나라도 있는 net인지(토큰 게임 안내 등에 사용).
pub fn has_immediate(net: &Net) -> bool {
    net.transitions.iter().any(|t| t.kind == TKind::Immediate)
}
