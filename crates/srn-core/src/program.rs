//! 전체 실행 오케스트레이션: DSL 소스 → 해석 결과(JSON 직렬화형).
//! CLI와 WASM이 공유하는 유일한 진입점이다.

use crate::analysis;
use crate::expr::EvalCtx;
use crate::lang::{self, Agg, SolveSpec};
use crate::model::{Marking, Net, ServerSem, TKind};
use crate::reach;
use crate::semantics;
use crate::structs;
use serde::Serialize;

const TRANSIENT_EPS: f64 = 1e-12;
const INTEGRAL_TOL: f64 = 1e-9;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RunOut {
    Transient {
        net: String,
        reward: String,
        points: Vec<Point>,
    },
    Stationary {
        net: String,
        reward: String,
        value: f64,
    },
    Integral {
        net: String,
        reward: String,
        from: f64,
        to: f64,
        value: f64,
    },
    Mtta {
        net: String,
        value: f64,
    },
    Invariants {
        net: String,
        invariants: Vec<structs::Invariant>,
    },
    /// 도달 가능 그래프 전체(vanishing 포함). 강의 4~6회차 시각화용.
    Reachability {
        net: String,
        places: Vec<String>,
        states: Vec<ReachState>,
        edges: Vec<ReachEdge>,
    },
    /// 입출력·incidence 행렬.
    Matrices {
        net: String,
        places: Vec<String>,
        transitions: Vec<String>,
        pre: Vec<Vec<i64>>,
        post: Vec<Vec<i64>>,
        incidence: Vec<Vec<i64>>,
    },
    /// param 민감도: 각 지점에서 프로그램을 param 덮어쓰기로 다시 계산한다.
    Sweep {
        net: String,
        reward: Option<String>,
        param: String,
        /// 무엇을 sweep했는지: "stationary" | "mtta" (serde 내부 태그 kind와 충돌해 rename).
        #[serde(rename = "solve_kind")]
        kind: &'static str,
        points: Vec<SweepPoint>,
    },
    /// 과도 시뮬레이션(독립 반복 실행 + 95% 신뢰구간).
    SimTransient {
        net: String,
        reward: String,
        reps: usize,
        points: Vec<crate::sim::SimPoint>,
    },
    /// 정상상태 시뮬레이션(warm-up 제거 + batch means 신뢰구간).
    SimStationary {
        net: String,
        reward: String,
        warmup: f64,
        batches: usize,
        batchlen: f64,
        mean: f64,
        hw: f64,
    },
    /// 개별 solve의 오류. 전체 프로그램을 죽이지 않고 결과에 섞어 돌려준다.
    Error {
        solve: String,
        message: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct ReachState {
    pub marking: Vec<u32>,
    pub tangible: bool,
    pub initial: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReachEdge {
    pub from: usize,
    pub to: usize,
    /// timed 간선은 전이율, immediate 간선은 확률(가중치 비율).
    pub transition: String,
    pub kind: &'static str,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SweepPoint {
    /// param 값.
    pub x: f64,
    pub v: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Point {
    pub t: f64,
    pub v: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransitionInfo {
    pub name: String,
    pub kind: &'static str,
    /// timed: rate. immediate: 0.
    pub rate: f64,
    pub mean: f64,
    /// DSL에서 rate로 지정되었는지(그래픽 편집기 재직렬화용).
    pub rate_given: bool,
    pub weight: f64,
    pub priority: i64,
    pub server: &'static str,
    pub ins: Vec<(String, u32)>,
    pub outs: Vec<(String, u32)>,
    pub inhs: Vec<(String, u32)>,
    pub reads: Vec<(String, u32)>,
    pub has_guard: bool,
    pub guard_text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaceInfo {
    pub name: String,
    pub tokens: u32,
}

/// 보상 정의 echo — 그래픽 편집기가 DSL을 재직렬화할 때 쓴다.
#[derive(Debug, Clone, Serialize)]
pub struct RewardInfo {
    pub name: String,
    /// "P" | "E"
    pub agg: &'static str,
    /// 사람이 읽는(다시 파싱 가능한) 식 텍스트.
    pub text: String,
}

/// solve 문 echo — 원문 대신 재직렬화 가능한 형태.
#[derive(Debug, Clone, Serialize)]
pub struct SolveEcho {
    pub kind: &'static str,
    pub net: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reward: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reps: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warmup: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batches: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batchlen: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetOut {
    pub name: String,
    pub places: Vec<PlaceInfo>,
    pub transitions: Vec<TransitionInfo>,
    /// 보상 정의 echo(재직렬화용).
    pub rewards: Vec<RewardInfo>,
    /// UI 자동 배치 좌표(SVG viewBox 460×260 기준).
    pub layout: Layout,
    /// 도달 가능 마킹 수와 tangible 상태 수.
    pub state_count: usize,
    pub tangible_count: usize,
    /// immediate 전이 포함 여부(토큰 게임 안내용).
    pub has_immediate: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Layout {
    pub places: Vec<(String, f64, f64)>,
    pub transitions: Vec<(String, f64, f64)>,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Serialize)]
pub struct Output {
    pub ok: bool,
    pub nets: Vec<NetOut>,
    pub runs: Vec<RunOut>,
    /// solve 문 echo(재직렬화용). 파싱 실패 시 비어 있다.
    pub solves: Vec<SolveEcho>,
    pub error: Option<String>,
}

/// 전체 프로그램을 실행한다. net 블록 하나의 오류는 전체를 실패시키고,
/// solve 하나의 오류는 RunOut::Error 항목으로 기록된다.
pub fn run_program(src: &str) -> Output {
    match run_program_inner(src) {
        Ok(out) => out,
        Err(e) => e,
    }
}

fn run_program_inner(src: &str) -> Result<Output, Output> {
    let ast = match lang::parse(src) {
        Ok(a) => a,
        Err(e) => {
            return Err(Output {
                ok: false,
                nets: vec![],
                runs: vec![],
                solves: vec![],
                error: Some(e.to_string()),
            })
        }
    };
    let program = match lang::compile(ast) {
        Ok(p) => p,
        Err(e) => {
            return Err(Output {
                ok: false,
                nets: vec![],
                runs: vec![],
                solves: vec![],
                error: Some(e.to_string()),
            })
        }
    };

    // solve 문 echo(그래픽 편집기 재직렬화용)
    let solves: Vec<SolveEcho> = program
        .solves
        .iter()
        .map(|spec| match spec {
            SolveSpec::Transient { net, reward, times } => SolveEcho {
                kind: "transient",
                net: program.nets[*net].net.name.clone(),
                reward: Some(program.nets[*net].rewards[*reward].name.clone()),
                times: Some(times.clone()),
                from: None,
                to: None,
                param: None,
                reps: None,
                seed: None,
                warmup: None,
                batches: None,
                batchlen: None,
            },
            SolveSpec::Stationary { net, reward } => SolveEcho {
                kind: "stationary",
                net: program.nets[*net].net.name.clone(),
                reward: Some(program.nets[*net].rewards[*reward].name.clone()),
                times: None,
                from: None,
                to: None,
                param: None,
                reps: None,
                seed: None,
                warmup: None,
                batches: None,
                batchlen: None,
            },
            SolveSpec::Integral { net, reward, from, to } => SolveEcho {
                kind: "integral",
                net: program.nets[*net].net.name.clone(),
                reward: Some(program.nets[*net].rewards[*reward].name.clone()),
                times: None,
                from: Some(*from),
                to: Some(*to),
                param: None,
                reps: None,
                seed: None,
                warmup: None,
                batches: None,
                batchlen: None,
            },
            SolveSpec::Mtta { net } => SolveEcho {
                kind: "mtta",
                net: program.nets[*net].net.name.clone(),
                reward: None,
                times: None,
                from: None,
                to: None,
                param: None,
                reps: None,
                seed: None,
                warmup: None,
                batches: None,
                batchlen: None,
            },
            SolveSpec::Invariants { net } => SolveEcho {
                kind: "invariants",
                net: program.nets[*net].net.name.clone(),
                reward: None,
                times: None,
                from: None,
                to: None,
                param: None,
                reps: None,
                seed: None,
                warmup: None,
                batches: None,
                batchlen: None,
            },
            SolveSpec::Reachability { net } => SolveEcho {
                kind: "reachability",
                net: program.nets[*net].net.name.clone(),
                reward: None,
                times: None,
                from: None,
                to: None,
                param: None,
                reps: None,
                seed: None,
                warmup: None,
                batches: None,
                batchlen: None,
            },
            SolveSpec::Matrices { net } => SolveEcho {
                kind: "matrices",
                net: program.nets[*net].net.name.clone(),
                reward: None,
                times: None,
                from: None,
                to: None,
                param: None,
                reps: None,
                seed: None,
                warmup: None,
                batches: None,
                batchlen: None,
            },
            SolveSpec::Sweep { net, reward, param, values, .. } => SolveEcho {
                kind: "sweep",
                net: program.nets[*net].net.name.clone(),
                reward: reward.map(|r| program.nets[*net].rewards[r].name.clone()),
                times: Some(values.clone()),
                from: None,
                to: None,
                param: Some(param.clone()),
                reps: None,
                seed: None,
                warmup: None,
                batches: None,
                batchlen: None,
            },
            SolveSpec::SimTransient { net, reward, times, reps, seed } => SolveEcho {
                kind: "simulate-transient",
                net: program.nets[*net].net.name.clone(),
                reward: Some(program.nets[*net].rewards[*reward].name.clone()),
                times: Some(times.clone()),
                from: None,
                to: None,
                param: None,
                reps: Some(*reps),
                seed: Some(*seed),
                warmup: None,
                batches: None,
                batchlen: None,
            },
            SolveSpec::SimStationary { net, reward, warmup, batches, batchlen, seed } => SolveEcho {
                kind: "simulate-stationary",
                net: program.nets[*net].net.name.clone(),
                reward: Some(program.nets[*net].rewards[*reward].name.clone()),
                times: None,
                from: None,
                to: None,
                param: None,
                reps: None,
                seed: Some(*seed),
                warmup: Some(*warmup),
                batches: Some(*batches),
                batchlen: Some(*batchlen),
            },
        })
        .collect();

    // net별 도달성 그래프를 지연 계산한다(여러 solve가 같은 net을 쓸 때 재사용).
    let mut ctmc_cache: Vec<Option<reach::Ctmc>> = program.nets.iter().map(|_| None).collect();
    let mut state_info: Vec<(usize, usize)> = program.nets.iter().map(|_| (0, 0)).collect();

    let mut nets_out = Vec::new();
    for cn in &program.nets {
        // 도달성은 상태 요약 표시용. 무한 상태공간 net(소스 전이 등)은
        // 표시만 0으로 두고 진행한다 — 시뮬레이션 solve는 여전히 가능해야 한다.
        // 정확 해석 solve는 ctmc_of에서 자체적으로 오류를 낸다.
        let (total, tangible) = match reach::reachability(&cn.net) {
            Ok(rg) => (rg.markings.len(), rg.tangible_orig.len()),
            Err(_) => (0, 0),
        };
        state_info[net_pos(&program, &cn.net.name)] = (total, tangible);
        nets_out.push(net_info(&cn.net, &cn.rewards, total, tangible));
    }

    let mut runs = Vec::new();
    for spec in &program.solves {
        let describe = solve_desc(spec, &program);
        if let Err(msg) = eval_solve(spec, &program, src, &mut ctmc_cache, &mut runs) {
            runs.push(RunOut::Error { solve: describe, message: msg });
        }
    }

    // 상태 수 정보를 net_info에 반영(위에서 채운 state_info 사용)
    for (i, no) in nets_out.iter_mut().enumerate() {
        let (total, tangible) = state_info[i];
        no.state_count = total;
        no.tangible_count = tangible;
    }

    Ok(Output { ok: true, nets: nets_out, runs, solves, error: None })
}

fn net_pos(program: &lang::Program, name: &str) -> usize {
    program.nets.iter().position(|n| n.net.name == name).unwrap()
}

fn solve_desc(spec: &SolveSpec, program: &lang::Program) -> String {
    let net_name = |i: usize| program.nets[i].net.name.clone();
    match spec {
        SolveSpec::Transient { net, reward, .. } => {
            format!("transient {}.{}", net_name(*net), program.nets[*net].rewards[*reward].name)
        }
        SolveSpec::Stationary { net, reward } => {
            format!("stationary {}.{}", net_name(*net), program.nets[*net].rewards[*reward].name)
        }
        SolveSpec::Integral { net, reward, from, to } => {
            format!("integral {}.{} [{from}..{to}]", net_name(*net), program.nets[*net].rewards[*reward].name)
        }
        SolveSpec::Mtta { net } => format!("mtta {}", net_name(*net)),
        SolveSpec::Invariants { net } => format!("invariants {}", net_name(*net)),
        SolveSpec::Reachability { net } => format!("reachability {}", net_name(*net)),
        SolveSpec::Matrices { net } => format!("matrices {}", net_name(*net)),
        SolveSpec::SimTransient { net, reward, .. } => {
            format!("simulate transient {}.{}", net_name(*net), program.nets[*net].rewards[*reward].name)
        }
        SolveSpec::SimStationary { net, reward, .. } => {
            format!("simulate stationary {}.{}", net_name(*net), program.nets[*net].rewards[*reward].name)
        }
        SolveSpec::Sweep { kind, net, reward, param, .. } => {
            let target = match reward {
                Some(r) => format!("{}.{}", net_name(*net), program.nets[*net].rewards[*r].name),
                None => net_name(*net),
            };
            format!("sweep {kind} {target} over {param}")
        }
    }
}

fn eval_solve(
    spec: &SolveSpec,
    program: &lang::Program,
    src: &str,
    ctmc_cache: &mut Vec<Option<reach::Ctmc>>,
    runs: &mut Vec<RunOut>,
) -> Result<(), String> {
    let net_name = |i: usize| program.nets[i].net.name.clone();
    match spec {
        SolveSpec::Transient { net, reward, times } => {
            let ctmc = ctmc_of(program, *net, ctmc_cache)?;
            let cn = &program.nets[*net];
            let rdef = &cn.rewards[*reward];
            let rvec = analysis::reward_vector(&cn.net, rdef, &ctmc.markings)?;
            let mut points = Vec::with_capacity(times.len());
            for &t in times {
                let v = analysis::transient_reward(&ctmc, &rvec, t, TRANSIENT_EPS)?;
                points.push(Point { t, v });
            }
            runs.push(RunOut::Transient {
                net: net_name(*net),
                reward: rdef.name.clone(),
                points,
            });
        }
        SolveSpec::Stationary { net, reward } => {
            let ctmc = ctmc_of(program, *net, ctmc_cache)?;
            let cn = &program.nets[*net];
            let rdef = &cn.rewards[*reward];
            let rvec = analysis::reward_vector(&cn.net, rdef, &ctmc.markings)?;
            let v = analysis::stationary_reward(&ctmc, &rvec)?;
            runs.push(RunOut::Stationary {
                net: net_name(*net),
                reward: rdef.name.clone(),
                value: v,
            });
        }
        SolveSpec::Integral { net, reward, from, to } => {
            let ctmc = ctmc_of(program, *net, ctmc_cache)?;
            let cn = &program.nets[*net];
            let rdef = &cn.rewards[*reward];
            let rvec = analysis::reward_vector(&cn.net, rdef, &ctmc.markings)?;
            let v = analysis::reward_integral(&ctmc, &rvec, *from, *to, INTEGRAL_TOL)?;
            runs.push(RunOut::Integral {
                net: net_name(*net),
                reward: rdef.name.clone(),
                from: *from,
                to: *to,
                value: v,
            });
        }
        SolveSpec::Mtta { net } => {
            let ctmc = ctmc_of(program, *net, ctmc_cache)?;
            let v = analysis::mtta(&ctmc)?;
            runs.push(RunOut::Mtta { net: net_name(*net), value: v });
        }
        SolveSpec::Invariants { net } => {
            let cn = &program.nets[*net];
            runs.push(RunOut::Invariants {
                net: net_name(*net),
                invariants: structs::p_invariants(&cn.net),
            });
        }
        SolveSpec::Reachability { net } => {
            // 시각화용 상한. 해석 자체는 state_count에 그대로 반영된다.
            const MAX_DISPLAY: usize = 600;
            let cn = &program.nets[*net];
            let rg = reach::reachability(&cn.net)
                .map_err(|e| format!("도달성 분석 실패: {e}"))?;
            if rg.markings.len() > MAX_DISPLAY {
                return Err(format!(
                    "도달 상태가 {}개라 그래프를 그리지 않습니다(상한 {})",
                    rg.markings.len(),
                    MAX_DISPLAY
                ));
            }
            let vanishing: std::collections::HashSet<usize> =
                rg.vanishing_orig.iter().copied().collect();
            let states: Vec<ReachState> = rg
                .markings
                .iter()
                .enumerate()
                .map(|(i, m)| ReachState {
                    marking: m.clone(),
                    tangible: !vanishing.contains(&i),
                    initial: i == rg.initial,
                })
                .collect();
            let edges: Vec<ReachEdge> = rg
                .edges
                .iter()
                .enumerate()
                .flat_map(|(from, list)| {
                    list.iter().map(move |&(to, kind, v, ti)| ReachEdge {
                        from,
                        to,
                        transition: cn.net.transitions[ti].name.clone(),
                        kind: match kind {
                            reach::EdgeKind::Timed => "timed",
                            reach::EdgeKind::Immediate => "immediate",
                        },
                        value: v,
                    })
                })
                .collect();
            runs.push(RunOut::Reachability {
                net: net_name(*net),
                places: cn.net.places.iter().map(|p| p.name.clone()).collect(),
                states,
                edges,
            });
        }
        SolveSpec::Matrices { net } => {
            let cn = &program.nets[*net];
            let m = structs::matrices(&cn.net);
            runs.push(RunOut::Matrices {
                net: net_name(*net),
                places: cn.net.places.iter().map(|p| p.name.clone()).collect(),
                transitions: cn.net.transitions.iter().map(|t| t.name.clone()).collect(),
                pre: m.pre,
                post: m.post,
                incidence: m.incidence,
            });
        }
        SolveSpec::SimTransient { net, reward, times, reps, seed } => {
            // 시뮬레이션은 상태공간 없이 트라젝토리로 계산한다(도달성 불필요).
            let cn = &program.nets[*net];
            let rdef = &cn.rewards[*reward];
            let points = crate::sim::simulate_transient(&cn.net, rdef, times, *reps, *seed)?;
            runs.push(RunOut::SimTransient {
                net: net_name(*net),
                reward: rdef.name.clone(),
                reps: *reps,
                points,
            });
        }
        SolveSpec::SimStationary { net, reward, warmup, batches, batchlen, seed } => {
            let cn = &program.nets[*net];
            let rdef = &cn.rewards[*reward];
            let (mean, hw) = crate::sim::simulate_stationary(
                &cn.net, rdef, *warmup, *batches, *batchlen, *seed,
            )?;
            runs.push(RunOut::SimStationary {
                net: net_name(*net),
                reward: rdef.name.clone(),
                warmup: *warmup,
                batches: *batches,
                batchlen: *batchlen,
                mean,
                hw,
            });
        }
        SolveSpec::Sweep { kind, net, reward, param, values } => {
            let mut points = Vec::with_capacity(values.len());
            for &v in values {
                // param을 덮어쓴 채 전체 프로그램을 다시 파싱·컴파일해 계산한다.
                let ast = lang::parse_with_overrides(src, &[(param.as_str(), v)])
                    .map_err(|e| format!("param {param}={v}에서 재파싱 실패: {e}"))?;
                let prog = lang::compile(ast).map_err(|e| e.to_string())?;
                let cn = &prog.nets[*net];
                let rg = reach::reachability(&cn.net)
                    .map_err(|e| format!("param {param}={v} 도달성 분석 실패: {e}"))?;
                let ctmc = reach::eliminate_vanishing(&rg)?;
                let value = match *kind {
                    "stationary" => {
                        let rdef = &cn.rewards[reward.expect("sweep stationary에는 reward가 있다")];
                        let rvec = analysis::reward_vector(&cn.net, rdef, &ctmc.markings)?;
                        analysis::stationary_reward(&ctmc, &rvec)?
                    }
                    _ => analysis::mtta(&ctmc)?,
                };
                points.push(SweepPoint { x: v, v: value });
            }
            // 서로 다른 param 값인데 결과가 전부 같으면 param이 쓰이지 않은 것이다.
            let distinct_x = values.iter().enumerate().any(|(i, &x)| i > 0 && (x - values[0]).abs() > 1e-12);
            if distinct_x && points.iter().all(|p| (p.v - points[0].v).abs() < 1e-12) {
                return Err(format!(
                    "param {param}을(를) 바꿔도 결과가 변하지 않습니다. param 선언과 사용 위치를 확인하세요"
                ));
            }
            runs.push(RunOut::Sweep {
                net: net_name(*net),
                reward: reward.map(|r| program.nets[*net].rewards[r].name.clone()),
                param: param.clone(),
                kind,
                points,
            });
        }
    }
    Ok(())
}

fn ctmc_of<'a>(
    program: &'a lang::Program,
    net: usize,
    cache: &'a mut Vec<Option<reach::Ctmc>>,
) -> Result<&'a reach::Ctmc, String> {
    if cache[net].is_none() {
        let rg = reach::reachability(&program.nets[net].net)
            .map_err(|e| format!("도달성 분석 실패: {e}"))?;
        let ctmc = reach::eliminate_vanishing(&rg)?;
        cache[net] = Some(ctmc);
    }
    Ok(cache[net].as_ref().unwrap())
}

fn net_info(
    net: &Net,
    rewards: &[lang::RewardDef],
    state_count: usize,
    tangible_count: usize,
) -> NetOut {
    let transitions = net
        .transitions
        .iter()
        .map(|t| TransitionInfo {
            name: t.name.clone(),
            kind: match t.kind {
                TKind::Timed => "timed",
                TKind::Immediate => "immediate",
            },
            rate: net.timed_rate(t),
            mean: t.mean,
            rate_given: t.rate_given,
            weight: t.weight,
            priority: t.priority,
            server: match t.server {
                ServerSem::Single => "single",
                ServerSem::Infinite => "infinite",
            },
            ins: t.ins.iter().map(|&(p, m)| (net.places[p].name.clone(), m)).collect(),
            outs: t.outs.iter().map(|&(p, m)| (net.places[p].name.clone(), m)).collect(),
            inhs: t.inhs.iter().map(|&(p, m)| (net.places[p].name.clone(), m)).collect(),
            reads: t.reads.iter().map(|&(p, m)| (net.places[p].name.clone(), m)).collect(),
            has_guard: t.guard.is_some(),
            guard_text: t.guard.as_ref().map(|g| g.render(net)).unwrap_or_default(),
        })
        .collect();
    NetOut {
        name: net.name.clone(),
        places: net
            .places
            .iter()
            .enumerate()
            .map(|(i, p)| PlaceInfo { name: p.name.clone(), tokens: net.init[i] })
            .collect(),
        transitions,
        rewards: rewards
            .iter()
            .map(|r| RewardInfo {
                name: r.name.clone(),
                agg: match r.agg {
                    lang::Agg::Prob(_) => "P",
                    lang::Agg::Mean(_) => "E",
                },
                text: match &r.agg {
                    lang::Agg::Prob(e) | lang::Agg::Mean(e) => e.render(net),
                },
            })
            .collect(),
        layout: auto_layout(net),
        state_count,
        tangible_count,
        has_immediate: reach::has_immediate(net),
    }
}

/// 간단한 자동 배치: 장소는 타원 위에, 전이는 연결된 장소의 무게중심.
fn auto_layout(net: &Net) -> Layout {
    let w = 460.0;
    let h = 260.0;
    let np = net.places.len();
    let mut places = Vec::with_capacity(np);
    for (i, p) in net.places.iter().enumerate() {
        if np == 1 {
            places.push((p.name.clone(), w / 2.0, h / 2.0));
        } else {
            let ang = -std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::TAU / np as f64;
            places.push((
                p.name.clone(),
                w / 2.0 + 150.0 * ang.cos(),
                h / 2.0 + 85.0 * ang.sin(),
            ));
        }
    }
    let pos = |name: &str| -> Option<(f64, f64)> {
        places.iter().find(|(n, _, _)| n == name).map(|&(_, x, y)| (x, y))
    };
    let mut transitions = Vec::new();
    let nt = net.transitions.len();
    for (ti, t) in net.transitions.iter().enumerate() {
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        for list in [&t.ins, &t.outs] {
            for &(p, _) in list.iter() {
                if let Some((x, y)) = pos(&net.places[p].name) {
                    xs.push(x);
                    ys.push(y);
                }
            }
        }
        // 아무 곳에도 붙지 않은 전이는 하단 중앙에 놓는다.
        if xs.is_empty() {
            transitions.push((t.name.clone(), w / 2.0, h - 30.0));
            continue;
        }
        let cx: f64 = xs.iter().sum::<f64>() / xs.len() as f64;
        let cy: f64 = ys.iter().sum::<f64>() / ys.len() as f64;
        // 중심 방향으로 살짝 밀어내고, 같은 무게중심의 전이들은 세로로 충분히 벌린다.
        let dx = cx - w / 2.0;
        let dy = cy - h / 2.0;
        let norm = (dx * dx + dy * dy).sqrt().max(1.0);
        let x = cx + (dx / norm) * 20.0;
        let y = cy + (dy / norm) * 20.0 + (ti as f64 - (nt as f64 - 1.0) / 2.0) * 72.0;
        let x = x.clamp(40.0, w - 40.0);
        let y = y.clamp(32.0, h - 32.0);
        transitions.push((t.name.clone(), x, y));
    }
    Layout { places, transitions, width: w, height: h }
}

// ---------------- Token Game API ----------------

#[derive(Debug, Clone, Serialize)]
pub struct EnabledT {
    pub transition: String,
    pub kind: &'static str,
    /// immediate면 활성 그룹(최고 우선순위) 소속 여부.
    pub in_max_priority: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenGameState {
    pub marking: Vec<u32>,
    pub place_names: Vec<String>,
    pub enabled: Vec<EnabledT>,
    /// vanishing 마킹 여부(immediate가 곧바로 발화해야 함)
    pub vanishing: bool,
}

pub fn token_game_state(net: &Net, marking: &Marking) -> TokenGameState {
    let max_group = semantics::enabled_immediate_max_priority(net, marking);
    let mut enabled = Vec::new();
    for (i, t) in net.transitions.iter().enumerate() {
        if !semantics::enabled(net, i, marking) {
            continue;
        }
        if t.kind == TKind::Immediate && !max_group.contains(&i) {
            enabled.push(EnabledT { transition: t.name.clone(), kind: "immediate", in_max_priority: false });
        } else {
            enabled.push(EnabledT {
                transition: t.name.clone(),
                kind: match t.kind {
                    TKind::Timed => "timed",
                    TKind::Immediate => "immediate",
                },
                in_max_priority: true,
            });
        }
    }
    TokenGameState {
        marking: marking.clone(),
        place_names: net.places.iter().map(|p| p.name.clone()).collect(),
        enabled,
        vanishing: !max_group.is_empty(),
    }
}

pub fn token_game_fire(net: &Net, marking: &Marking, transition: &str) -> Result<Marking, String> {
    let ti = net
        .transition_id(transition)
        .ok_or_else(|| format!("전이 {transition}이(가) 없습니다"))?;
    if !semantics::enabled(net, ti, marking) {
        return Err(format!("전이 {transition}은(는) 현재 마킹에서 활성이 아닙니다"));
    }
    Ok(semantics::fire(net, ti, marking))
}

/// 보상 집계 형태(확인용).
pub fn agg_is_prob(agg: &Agg) -> bool {
    matches!(agg, Agg::Prob(_))
}

/// 파서가 만든 net을 UI용 정보로 내보낸다(토큰 게임 초기 화면).
pub fn compile_net(src: &str) -> Result<(Net, Vec<lang::RewardDef>), String> {
    let ast = lang::parse(src).map_err(|e| e.to_string())?;
    let program = lang::compile(ast).map_err(|e| e.to_string())?;
    let cn = program
        .nets
        .into_iter()
        .next()
        .ok_or("net 정의가 없습니다")?;
    Ok((cn.net, cn.rewards))
}

/// 마킹에서 보상 값을 계산한다(토큰 게임 패널 표시용).
pub fn reward_at_marking(net: &Net, reward: &lang::RewardDef, marking: &Marking) -> Result<f64, String> {
    let expr = match &reward.agg {
        Agg::Prob(e) | Agg::Mean(e) => e,
    };
    let ctx = EvalCtx { net, marking };
    expr.eval_num(&ctx)
}
