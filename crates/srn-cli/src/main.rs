//! srn — .srn DSL 파일을 실행하는 명령줄 도구.
//!
//! 사용법:
//!   srn run model.srn            # 사람이 읽는 요약 출력
//!   srn run model.srn --json     # 전체 결과 JSON
//!   srn run model.srn --result   # RESULT CSV 라인만 (강의 파이프라인 호환)

use srn_core::program::RunOut;
use srn_core::run_program;
use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 || args[0] != "run" {
        eprintln!("사용법: srn run <model.srn> [--json] [--result]");
        std::process::exit(2);
    }
    let path = &args[1];
    let as_json = args.iter().any(|a| a == "--json");
    let result_only = args.iter().any(|a| a == "--result");

    let mut src = String::new();
    if path == "-" {
        std::io::stdin().read_to_string(&mut src).expect("stdin 읽기 실패");
    } else {
        match std::fs::read_to_string(path) {
            Ok(s) => src = s,
            Err(e) => {
                eprintln!("파일을 읽을 수 없습니다({path}): {e}");
                std::process::exit(2);
            }
        }
    }

    let out = run_program(&src);
    if let Some(err) = &out.error {
        eprintln!("{err}");
        std::process::exit(1);
    }
    if as_json {
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
        return;
    }
    if result_only {
        emit_result_lines(&out);
        return;
    }
    for net in &out.nets {
        println!("net {} — 장소 {}개, 전이 {}개, 도달 마킹 {}개(tangible {})",
            net.name, net.places.len(), net.transitions.len(), net.state_count, net.tangible_count);
    }
    emit_result_lines(&out);
    let errs: Vec<&RunOut> = out.runs.iter().filter(|r| matches!(r, RunOut::Error { .. })).collect();
    if !errs.is_empty() {
        eprintln!("{}개의 solve가 실패했습니다(--json으로 상세 확인)", errs.len());
        std::process::exit(3);
    }
}

fn emit_result_lines(out: &srn_core::Output) {
    for r in &out.runs {
        match r {
            RunOut::Transient { net, reward, points } => {
                for p in points {
                    println!("RESULT,{net},{reward},{},{}", fmt(p.t), fmt(p.v));
                }
            }
            RunOut::Stationary { net, reward, value } => {
                println!("STATIONARY,{net},{reward},{}", fmt(*value));
            }
            RunOut::Integral { net, reward, from, to, value } => {
                println!("INTEGRAL,{net},{reward},{},{},{}", fmt(*from), fmt(*to), fmt(*value));
            }
            RunOut::Mtta { net, value } => {
                println!("MTTA,{net},{}", fmt(*value));
            }
            RunOut::Invariants { net, invariants } => {
                for inv in invariants {
                    let terms: Vec<String> = inv
                        .places
                        .iter()
                        .map(|(n, c)| format!("{c}·{n}"))
                        .collect();
                    println!("INVARIANT,{net},{} = {}", terms.join(" + "), inv.initial_value);
                }
            }
            RunOut::Reachability { net, states, edges, .. } => {
                let nv = states.iter().filter(|s| !s.tangible).count();
                println!("REACH_STATES,{net},{},{},{}", states.len(), states.len() - nv, nv);
                for (i, s) in states.iter().enumerate() {
                    let m: Vec<String> = s.marking.iter().map(|v| v.to_string()).collect();
                    println!(
                        "REACH_STATE,{net},{},{},{},{}",
                        i,
                        m.join(";"),
                        if s.tangible { "tangible" } else { "vanishing" },
                        s.initial
                    );
                }
                for e in edges {
                    println!(
                        "REACH,{net},{},{},{},{},{}",
                        e.from,
                        e.to,
                        e.transition,
                        e.kind,
                        fmt(e.value)
                    );
                }
            }
            RunOut::Matrices { net, places, transitions, pre, post, incidence } => {
                let row = |name: &str, m: &Vec<Vec<i64>>| {
                    for (p, row) in places.iter().zip(m.iter()) {
                        let vs: Vec<String> = row.iter().map(|v| v.to_string()).collect();
                        println!("MATRIX,{net},{name},{p},{}", vs.join(" "));
                    }
                };
                let _ = transitions;
                row("pre", pre);
                row("post", post);
                row("incidence", incidence);
            }
            RunOut::Sweep { net, param, points, .. } => {
                for p in points {
                    println!("SWEEP,{net},{},{},{}", param, fmt(p.x), fmt(p.v));
                }
            }
            RunOut::SimTransient { net, reward, reps, points } => {
                for p in points {
                    println!("SIM,{net},{reward},{},{},{},{}", fmt(p.t), fmt(p.mean), fmt(p.hw), reps);
                }
            }
            RunOut::SimStationary { net, reward, warmup, batches, batchlen, mean, hw } => {
                println!(
                    "SIMSTAT,{net},{reward},{},{},{},{},{}",
                    fmt(*warmup),
                    batches,
                    fmt(*batchlen),
                    fmt(*mean),
                    fmt(*hw)
                );
            }
            RunOut::Error { solve, message } => {
                eprintln!("ERROR,{solve},{message}");
            }
        }
    }
}

fn fmt(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v:.9}")
    }
}
