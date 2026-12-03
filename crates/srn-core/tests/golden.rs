//! 강사용 검산 기준값(golden) 테스트.
//! 값은 18회 슬라이드 과정의 강사 검산표와 일치해야 한다(허용오차 1e-6).

use srn_core::run_program;

fn run(src: &str) -> srn_core::Output {
    let out = run_program(src);
    assert!(out.ok, "프로그램 실패: {:?}", out.error);
    out
}

fn transient_value(out: &srn_core::Output, idx: usize, point: usize) -> f64 {
    match &out.runs[idx] {
        srn_core::program::RunOut::Transient { points, .. } => points[point].v,
        other => panic!("runs[{idx}]가 transient가 아닙니다: {other:?}"),
    }
}

fn stationary_value(out: &srn_core::Output, idx: usize) -> f64 {
    match &out.runs[idx] {
        srn_core::program::RunOut::Stationary { value, .. } => *value,
        other => panic!("runs[{idx}]가 stationary가 아닙니다: {other:?}"),
    }
}

fn integral_value(out: &srn_core::Output, idx: usize) -> f64 {
    match &out.runs[idx] {
        srn_core::program::RunOut::Integral { value, .. } => *value,
        other => panic!("runs[{idx}]가 integral이 아닙니다: {other:?}"),
    }
}

fn single_machine(repair_mean: f64, up_tokens: u32) -> String {
    format!(
        "net single {{
    place Up tokens {up_tokens};
    place Down tokens 0;
    timed Fail {{ in Up; out Down; mean 100; }}
    timed Repair {{ in Down; out Up; mean {repair_mean}; }}
    reward avail = P{{ #Up == 1 }};
    reward n_up = E{{ #Up }};
}}
solve stationary single.avail;
solve stationary single.n_up;"
    )
}

const DOWN_START: &str = "\
net single {
    place Up tokens 0;
    place Down tokens 1;
    timed Fail { in Up; out Down; mean 100; }
    timed Repair { in Down; out Up; mean 10; }
    reward avail = P{ #Up == 1 };
}
solve transient single.avail at [10, 20, 50, 200];
solve integral single.avail from 0 to 10;";

const TWO_MACHINE: &str = "\
param fail_mean = 100;
param repair_mean = 10;

net two_machines {
    place Up tokens 2;
    place Down tokens 0;
    place Repairman tokens 1;
    timed Fail { in Up; out Down; mean fail_mean; server infinite; }
    timed Repair { in Down, Repairman; out Up, Repairman; mean repair_mean; }
    reward any_up = P{ #Up > 0 };
    reward mean_up = E{ #Up };
}
solve stationary two_machines.any_up;
solve stationary two_machines.mean_up;";

const TWO_REPAIRMEN: &str = "\
net two_machines {
    place Up tokens 2;
    place Down tokens 0;
    place Repairman tokens 2;
    timed Fail { in Up; out Down; mean 100; server infinite; }
    timed Repair { in Down, Repairman; out Up, Repairman; mean 10; server infinite; }
    reward any_up = P{ #Up > 0 };
    reward mean_up = E{ #Up };
}
solve stationary two_machines.any_up;
solve stationary two_machines.mean_up;";

const ERLANG: &str = "\
net exp_repair {
    place Broken tokens 1;
    place Done tokens 0;
    timed Fix { in Broken; out Done; mean 10; }
    reward done = P{ #Done == 1 };
}
net erlang_repair {
    place Broken tokens 1;
    place Phase tokens 0;
    place Done tokens 0;
    timed Step1 { in Broken; out Phase; mean 5; }
    timed Step2 { in Phase; out Done; mean 5; }
    reward done = P{ #Done == 1 };
}
solve transient exp_repair.done at [5, 10, 20];
solve transient erlang_repair.done at [5, 10, 20];";

const QUEUE: &str = "\
net mm12 {
    place Sys tokens 0;
    timed Arrive { out Sys; rate 0.8; guard #Sys < 2; }
    timed Serve { in Sys; mean 1; }
    reward full = P{ #Sys == 2 };
    reward mean_n = E{ #Sys };
    reward throughput = E{ rate(Serve) };
}
solve stationary mm12.full;
solve stationary mm12.mean_n;
solve stationary mm12.throughput;";

const ABSORB: &str = "\
net absorb {
    place Up tokens 1;
    place Down tokens 0;
    place Dead tokens 0;
    timed Fail { in Up; out Dead; mean 100; }
    timed Repair { in Down; out Up; mean 10; }
    timed Crash { in Up; out Down; rate 0.001; }
    reward alive = P{ #Up == 1 };
}
solve transient absorb.alive at [10, 100];
solve mtta absorb;";

#[test]
fn stationary_single_machine() {
    let out = run(&single_machine(10.0, 1));
    assert!((stationary_value(&out, 0) - 10.0 / 11.0).abs() < 1e-6); // 0.909091
    assert!((stationary_value(&out, 1) - 10.0 / 11.0).abs() < 1e-6); // E{#Up} 동일

    let out = run(&single_machine(20.0, 1));
    assert!((stationary_value(&out, 0) - 5.0 / 6.0).abs() < 1e-6); // 0.833333
}

#[test]
fn transient_down_start() {
    let out = run(DOWN_START);
    assert!((transient_value(&out, 0, 0) - 0.606481).abs() < 1e-6);
    // 적분: 첫 10시간 기대 가동시간 3.577447
    assert!((integral_value(&out, 1) - 3.577447).abs() < 1e-6);
    // 충분히 긴 시간(200h)에서 정상값 10/11로 수렴
    assert!((transient_value(&out, 0, 3) - 10.0 / 11.0).abs() < 1e-8);
}

#[test]
fn stationary_two_machines_one_repairman() {
    let out = run(TWO_MACHINE);
    assert!((stationary_value(&out, 0) - 0.983607).abs() < 1e-6);
    assert!((stationary_value(&out, 1) - 1.803279).abs() < 1e-6);
}

#[test]
fn stationary_two_machines_two_repairmen() {
    let out = run(TWO_REPAIRMEN);
    assert!((stationary_value(&out, 0) - 0.991736).abs() < 1e-6);
    assert!((stationary_value(&out, 1) - 1.818182).abs() < 1e-6);
}

#[test]
fn erlang_vs_exponential_completion() {
    let out = run(ERLANG);
    let exp = [0.393469, 0.632121, 0.864665];
    let erl = [0.264241, 0.593994, 0.908422];
    for k in 0..3 {
        assert!((transient_value(&out, 0, k) - exp[k]).abs() < 1e-6);
        assert!((transient_value(&out, 1, k) - erl[k]).abs() < 1e-6);
    }
}

#[test]
fn stationary_mm12_queue() {
    let out = run(QUEUE);
    assert!((stationary_value(&out, 0) - 0.262295).abs() < 1e-6);
    assert!((stationary_value(&out, 1) - 0.852459).abs() < 1e-6);
    assert!((stationary_value(&out, 2) - 0.590164).abs() < 1e-6);
}

#[test]
fn absorbing_and_mtta() {
    let out = run(ABSORB);
    // 수렴: 살아남을 확률은 결국 0으로 감쇠
    assert!(transient_value(&out, 0, 0) > transient_value(&out, 0, 1));
    // mtta는 유한해야 하고 RunOut::Mtta로 나와야 한다
    match &out.runs[1] {
        srn_core::program::RunOut::Mtta { value, .. } => {
            assert!(*value > 0.0 && value.is_finite());
        }
        other => panic!("runs[1]가 mtta가 아닙니다: {other:?}"),
    }
}

#[test]
fn immediate_branching_probability() {
    // 즉시 전이 가중치 1:3 분기 — vanishing 제거가 확률을 정확히 반영해야 한다.
    let src = "\
net branch {
    place Start tokens 1;
    place A tokens 0;
    place B tokens 0;
    immediate GoA { in Start; out A; weight 1; }
    immediate GoB { in Start; out B; weight 3; }
    reward pa = P{ #A == 1 };
    reward pb = P{ #B == 1 };
}
solve stationary branch.pa;
solve stationary branch.pb;";
    let out = run(src);
    assert!((stationary_value(&out, 0) - 0.25).abs() < 1e-9);
    assert!((stationary_value(&out, 1) - 0.75).abs() < 1e-9);
}

#[test]
fn priority_overrides_weight() {
    let src = "\
net prio {
    place Start tokens 1;
    place A tokens 0;
    place B tokens 0;
    immediate GoA { in Start; out A; weight 9; priority 1; }
    immediate GoB { in Start; out B; weight 1; priority 2; }
    reward pa = P{ #A == 1 };
    reward pb = P{ #B == 1 };
}
solve stationary prio.pa;
solve stationary prio.pb;";
    let out = run(src);
    assert!((stationary_value(&out, 0) - 0.0).abs() < 1e-9);
    assert!((stationary_value(&out, 1) - 1.0).abs() < 1e-9);
}

#[test]
fn invariants_two_machines() {
    let out = run(&format!("{TWO_MACHINE}\nsolve invariants two_machines;"));
    match &out.runs[2] {
        srn_core::program::RunOut::Invariants { invariants, .. } => {
            // #Up + #Down = 2, #Repairman = 1 불변량이 있어야 한다.
            assert!(invariants.iter().any(|inv| {
                let up = coeff(inv, "Up");
                let down = coeff(inv, "Down");
                up == 1 && down == 1 && inv.initial_value == 2
            }));
            assert!(invariants.iter().any(|inv| {
                coeff(inv, "Repairman") == 1 && inv.initial_value == 1
            }));
        }
        other => panic!("invariants 결과가 아닙니다: {other:?}"),
    }
}

fn coeff(
    inv: &srn_core::structs::Invariant,
    name: &str,
) -> i64 {
    inv.places.iter().find(|(n, _)| n == name).map(|(_, c)| *c).unwrap_or(0)
}

#[test]
fn reachability_branch_net() {
    // immediate 분기 net: 초기 마킹은 vanishing, A/B는 tangible.
    let src = "\
net branch {
    place Start tokens 1;
    place A tokens 0;
    place B tokens 0;
    immediate GoA { in Start; out A; weight 1; }
    immediate GoB { in Start; out B; weight 3; }
    reward pa = P{ #A == 1 };
}
solve reachability branch;";
    let out = run(src);
    match &out.runs[0] {
        srn_core::program::RunOut::Reachability { states, edges, .. } => {
            assert_eq!(states.len(), 3);
            assert!(states[0].initial);
            assert!(!states[0].tangible, "Start는 vanishing이어야 한다");
            assert!(states[1].tangible && states[2].tangible);
            assert_eq!(edges.len(), 2);
            let mut vals: Vec<(String, f64)> =
                edges.iter().map(|e| (e.transition.clone(), e.value)).collect();
            vals.sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(vals[0].0, "GoA");
            assert!((vals[0].1 - 0.25).abs() < 1e-12, "GoA 확률 1/4: {:?}", vals);
            assert!((vals[1].1 - 0.75).abs() < 1e-12, "GoB 확률 3/4: {:?}", vals);
            assert!(edges.iter().all(|e| e.kind == "immediate" && e.from == 0));
        }
        other => panic!("reachability 결과가 아닙니다: {other:?}"),
    }
}

#[test]
fn matrices_two_machines() {
    let out = run(&format!("{TWO_MACHINE}\nsolve matrices two_machines;"));
    match &out.runs[2] {
        srn_core::program::RunOut::Matrices { places, transitions, pre, post, incidence, .. } => {
            assert_eq!(places.len(), 3);
            assert_eq!(transitions, &vec!["Fail".to_string(), "Repair".to_string()]);
            let row = |m: &Vec<Vec<i64>>, p: &str| -> Vec<i64> {
                let i = places.iter().position(|n| n == p).unwrap();
                m[i].clone()
            };
            assert_eq!(row(pre, "Up"), vec![1, 0], "Fail은 Up을 소비");
            assert_eq!(row(pre, "Repairman"), vec![0, 1]);
            assert_eq!(row(post, "Up"), vec![0, 1], "Repair는 Up을 생성");
            // C = Post - Pre: Up행은 [-1, 1], Repairman행은 [0, 0]
            assert_eq!(row(incidence, "Up"), vec![-1, 1]);
            assert_eq!(row(incidence, "Down"), vec![1, -1]);
            assert_eq!(row(incidence, "Repairman"), vec![0, 0]);
        }
        other => panic!("matrices 결과가 아닙니다: {other:?}"),
    }
}

#[test]
fn rewards_and_solves_echo() {
    // 그래픽 편집기 재직렬화용 echo: 보상식·solve 문이 다시 파싱 가능한 형태로 나와야 한다.
    let src = "\
net mm12 {
    place Sys tokens 0;
    timed Arrive { out Sys; rate 0.8; guard #Sys < 2; }
    timed Serve  { in Sys; mean 1; }
    reward full       = P{ #Sys == 2 };
    reward throughput = E{ rate(Serve) };
}
solve stationary mm12.full;
solve transient mm12.throughput at [1, 2.5];";
    let out = run(src);
    let net = &out.nets[0];
    assert_eq!(net.rewards.len(), 2);
    assert_eq!(net.rewards[0].name, "full");
    assert_eq!(net.rewards[0].agg, "P");
    assert_eq!(net.rewards[0].text, "#Sys == 2");
    assert_eq!(net.rewards[1].agg, "E");
    assert_eq!(net.rewards[1].text, "rate(Serve)");
    let arr = net.transitions.iter().find(|t| t.name == "Arrive").unwrap();
    assert!(arr.rate_given, "rate로 지정한 전이는 rate_given=true");
    assert_eq!(arr.guard_text, "#Sys < 2");
    let srv = net.transitions.iter().find(|t| t.name == "Serve").unwrap();
    assert!(!srv.rate_given, "mean으로 지정한 전이는 rate_given=false");
    assert_eq!(out.solves.len(), 2);
    assert_eq!(out.solves[0].kind, "stationary");
    assert_eq!(out.solves[0].net, "mm12");
    assert_eq!(out.solves[0].reward.as_deref(), Some("full"));
    assert_eq!(out.solves[1].kind, "transient");
    let times = out.solves[1].times.as_deref().unwrap();
    assert_eq!(times.len(), 2);
    assert!((times[1] - 2.5).abs() < 1e-12);
}

#[test]
fn read_arc_crew_model() {
    // read arc로 수리인력을 모델링: in+out 쌍과 동일한 해석 결과가 나와야 한다.
    let src = "\
param fail_mean = 100;
param repair_mean = 10;

net crew_read {
    place Up tokens 2;
    place Down tokens 0;
    place Crew tokens 1;
    timed Fail   { in Up; out Down; mean fail_mean; server infinite; }
    timed Repair { in Down; out Up; read Crew; mean repair_mean; }
    reward any_up = P{ #Up > 0 };
    reward mean_up = E{ #Up };
}
solve stationary crew_read.any_up;
solve stationary crew_read.mean_up;
solve invariants crew_read;
solve matrices crew_read;";
    let out = run(src);
    assert!((stationary_value(&out, 0) - 0.983606557).abs() < 1e-6, "read arc any_up");
    assert!((stationary_value(&out, 1) - 1.803278689).abs() < 1e-6, "read arc mean_up");
    match &out.runs[2] {
        srn_core::program::RunOut::Invariants { invariants, .. } => {
            assert!(invariants.iter().any(|inv| coeff(inv, "Crew") == 1 && inv.initial_value == 1));
            assert!(invariants.iter().any(|inv| {
                coeff(inv, "Up") == 1 && coeff(inv, "Down") == 1 && inv.initial_value == 2
            }));
        }
        other => panic!("invariants 아님: {other:?}"),
    }
    match &out.runs[3] {
        // read arc는 incidence에 기여하지 않는다: Crew행 = 0
        srn_core::program::RunOut::Matrices { places, incidence, .. } => {
            let crew = places.iter().position(|p| p == "Crew").unwrap();
            assert!(incidence[crew].iter().all(|&v| v == 0), "read arc incidence 기여 없음");
            let up = places.iter().position(|p| p == "Up").unwrap();
            assert_eq!(incidence[up], vec![-1, 1]);
        }
        other => panic!("matrices 아님: {other:?}"),
    }
}

#[test]
fn sweep_repair_mean() {
    // 가용도 = 100/(100+mean): 5→0.952381, 10→0.909091, 30→0.769231
    let src = "\
param repair_mean = 10;
net single {
    place Up tokens 1;
    place Down tokens 0;
    timed Fail   { in Up; out Down; mean 100; }
    timed Repair { in Down; out Up; mean repair_mean; }
    reward avail = P{ #Up == 1 };
}
solve sweep stationary single.avail over repair_mean from 5 to 30 step 5;";
    let out = run(src);
    match &out.runs[0] {
        srn_core::program::RunOut::Sweep { points, param, .. } => {
            assert_eq!(param, "repair_mean");
            assert_eq!(points.len(), 6, "5..30 step5 = 6점");
            assert!((points[0].x - 5.0).abs() < 1e-12);
            assert!((points[0].v - 100.0 / 105.0).abs() < 1e-9, "{:?}", points[0]);
            assert!((points[1].v - 100.0 / 110.0).abs() < 1e-9);
            assert!((points[5].x - 30.0).abs() < 1e-9);
            assert!((points[5].v - 100.0 / 130.0).abs() < 1e-9, "{:?}", points[5]);
        }
        other => panic!("sweep 아님: {other:?}"),
    }
}

#[test]
fn sweep_mtta_and_unused_param_error() {
    // Crash가 없는 단순 생존모델은 MTTA가 고정 — 대신 흡수율을 param으로 sweep.
    let src = "\
param fail_mean = 100;
net life {
    place Alive tokens 1;
    place Dead tokens 0;
    timed Die { in Alive; out Dead; mean fail_mean; }
}
solve sweep mtta life over fail_mean at [50, 100, 200];";
    let out = run(src);
    match &out.runs[0] {
        srn_core::program::RunOut::Sweep { points, kind, .. } => {
            assert_eq!(*kind, "mtta");
            assert!((points[0].v - 50.0).abs() < 1e-9);
            assert!((points[1].v - 100.0).abs() < 1e-9);
            assert!((points[2].v - 200.0).abs() < 1e-9);
        }
        other => panic!("sweep 아님: {other:?}"),
    }
    // 모델에 영향을 주지 않는 param은 오류로 알려준다.
    let bad = src.replace("over fail_mean", "over unused_p");
    let out2 = run_program(&bad);
    assert!(out2.ok);
    assert!(matches!(
        &out2.runs[0],
        srn_core::program::RunOut::Error { .. }
    ));
}

#[test]
fn simulate_transient_and_stationary_single_machine() {
    // 시뮬레이션 추정치는 해석값 10/11 근처여야 한다(고정 seed → 결정론적).
    let src = "\
net single {
    place Up tokens 1;
    place Down tokens 0;
    timed Fail   { in Up; out Down; mean 100; }
    timed Repair { in Down; out Up; mean 10; }
    reward avail = P{ #Up == 1 };
}
solve simulate transient single.avail at [10, 50, 200] reps 2000 seed 7;
solve simulate stationary single.avail warmup 2000 batches 30 batchlen 500 seed 11;";
    let out = run(src);
    match &out.runs[0] {
        srn_core::program::RunOut::SimTransient { points, reps, .. } => {
            assert_eq!(*reps, 2000);
            assert_eq!(points.len(), 3);
            // t=200: 해석값 0.9091 근처, CI 반폭은 0 이상 유의미한 크기
            assert!((points[2].mean - 10.0 / 11.0).abs() < 0.03, "t=200: {:?}", points[2]);
            assert!(points[2].hw > 0.0 && points[2].hw < 0.05, "hw: {:?}", points[2]);
            // t=10(초기 과도)은 해석값 0.9091보다 훨씬 높아야 한다
            assert!(points[0].mean > 0.93, "t=10: {:?}", points[0]);
        }
        other => panic!("sim-transient 아님: {other:?}"),
    }
    match &out.runs[1] {
        srn_core::program::RunOut::SimStationary { mean, hw, batches, .. } => {
            assert_eq!(*batches, 30);
            assert!((mean - 10.0 / 11.0).abs() < 0.02, "batch means mean: {mean}");
            assert!(*hw > 0.0 && *hw < 0.05, "hw: {hw}");
        }
        other => panic!("sim-stationary 아님: {other:?}"),
    }
}

#[test]
fn simulate_immediate_branch_and_unbounded_net() {
    // immediate 분기 net: 장기 시뮬레이션으로 pa → 0.25 수렴
    let src = "\
net branch {
    place Start tokens 1;
    place A tokens 0;
    place B tokens 0;
    immediate GoA { in Start; out A; weight 1; }
    immediate GoB { in Start; out B; weight 3; }
    reward pa = P{ #A == 1 };
}
solve simulate transient branch.pa at [5] reps 4000 seed 3;";
    let out = run(src);
    match &out.runs[0] {
        srn_core::program::RunOut::SimTransient { points, .. } => {
            assert!((points[0].mean - 0.25).abs() < 0.03, "{:?}", points[0]);
        }
        other => panic!("sim 아님: {other:?}"),
    }
    // 무한 상태공간 net(소스 전이): 시뮬레이션은 동작해야 한다
    let src2 = "\
net srcnet {
    place P tokens 0;
    timed Gen { out P; rate 1; }
    reward n = E{ #P };
}
solve simulate transient srcnet.n at [5, 10] reps 200 seed 5;";
    let out2 = run(src2);
    match &out2.runs[0] {
        srn_core::program::RunOut::SimTransient { points, .. } => {
            // Poisson(5)·Poisson(10) 평균 부근
            assert!((points[0].mean - 5.0).abs() < 1.5, "{:?}", points[0]);
            assert!((points[1].mean - 10.0).abs() < 2.5, "{:?}", points[1]);
        }
        other => panic!("무한 net sim 아님: {other:?}"),
    }
}

#[test]
fn capacity_choice_mm1k() {
    // 18회차 종합 예제: M/M/1/K ρ=0.8의 만원 확률·평균 고객·처리율
    let mk = |cap: usize| {
        format!(
            "param arr = 0.8;
net mm{cap} {{
    place Sys tokens 0;
    timed Arrive {{ out Sys; rate arr; guard #Sys < {cap}; }}
    timed Serve  {{ in Sys; mean 1; }}
    reward full       = P{{ #Sys == {cap} }};
    reward mean_n     = E{{ #Sys }};
    reward throughput = E{{ rate(Serve) }};
}}
solve stationary mm{cap}.full;
solve stationary mm{cap}.mean_n;
solve stationary mm{cap}.throughput;"
        )
    };
    let cases = [
        (1usize, 0.444444444, 0.444444444, 0.444444444),
        (3, 0.173441734, 1.224932249, 0.661246612),
    ];
    for (cap, full, mean_n, thr) in cases {
        let out = run(&mk(cap));
        assert!((stationary_value(&out, 0) - full).abs() < 1e-6, "K={cap} full");
        assert!((stationary_value(&out, 1) - mean_n).abs() < 1e-6, "K={cap} mean_n");
        assert!((stationary_value(&out, 2) - thr).abs() < 1e-6, "K={cap} throughput");
    }
}
