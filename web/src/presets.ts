// 예제 모델 모음 — 강의 검산 기준값을 재현하는 .srn 프로그램들.
// 각 예제의 기댓값은 슬라이드 과정 강사용 검산표와 일치한다.
// group은 예제 선택 상자의 강의 회차 그룹이다.

export interface Preset { id: string; name: string; group: string; code: string; note: string }

const curveList = "[0,1,2,3,4,5,6,7,8,9,10,12,15,20,25,30,40,50,60]";

export const PRESETS: Preset[] = [
  {
    id: "curve_up",
    group: "1·10회 — 가용도 곡선·적분",
    name: "장비 한 대 · 작동 시작 곡선 (0–60h)",
    note: "수렴값 10/11 = 0.909091",
    code: `// 장비 한 대: 작동 상태에서 시작한 가용도 곡선
net single {
    place Up tokens 1;
    place Down tokens 0;
    timed Fail   { in Up;    out Down; mean 100; }
    timed Repair { in Down;  out Up;   mean 10;  }
    reward avail = P{ #Up == 1 };
}
solve transient single.avail at ${curveList};`,
  },
  {
    id: "curve_down",
    group: "1·10회 — 가용도 곡선·적분",
    name: "장비 한 대 · 고장 시작 곡선 (0–60h)",
    note: "t=10에서 0.606481",
    code: `// 장비 한 대: 고장 상태에서 시작한 가용도 곡선
net single {
    place Up tokens 0;
    place Down tokens 1;
    timed Fail   { in Up;    out Down; mean 100; }
    timed Repair { in Down;  out Up;   mean 10;  }
    reward avail = P{ #Up == 1 };
}
solve transient single.avail at ${curveList};`,
  },
  {
    id: "integral_down",
    group: "1·10회 — 가용도 곡선·적분",
    name: "장비 한 대 · 고장 시작: 시점값과 기대 가동시간",
    note: "t=10 → 0.606481, ∫₀¹⁰ → 3.577447",
    code: `// 시점 확률과 첫 10시간의 기대 가동시간(누적 보상) 비교
net single {
    place Up tokens 0;
    place Down tokens 1;
    timed Fail   { in Up;    out Down; mean 100; }
    timed Repair { in Down;  out Up;   mean 10;  }
    reward avail = P{ #Up == 1 };
}
solve transient single.avail at [10, 200];
solve integral single.avail from 0 to 10;`,
  },
  {
    id: "two_machines",
    group: "4·5·8·9회 — 공유 수리·보상",
    name: "장비 두 대 · 수리인력 1 vs 2 (+ 도달그래프·행렬)",
    note: "0.983607/1.803279 vs 0.991736/1.818182",
    code: `// 공유 수리인력 모델. Fail은 infinite-server(작동 대수만큼 독립 고장).
param fail_mean = 100;
param repair_mean = 10;

net crew1 {
    place Up tokens 2;
    place Down tokens 0;
    place Crew tokens 1;
    timed Fail   { in Up; out Down; mean fail_mean; server infinite; }
    timed Repair { in Down, Crew; out Up, Crew; mean repair_mean; }
    reward any_up = P{ #Up > 0 };
    reward mean_up = E{ #Up };
}
net crew2 {
    place Up tokens 2;
    place Down tokens 0;
    place Crew tokens 2;
    timed Fail   { in Up; out Down; mean fail_mean; server infinite; }
    timed Repair { in Down, Crew; out Up, Crew; mean repair_mean; server infinite; }
    reward any_up = P{ #Up > 0 };
    reward mean_up = E{ #Up };
}
solve stationary crew1.any_up;
solve stationary crew1.mean_up;
solve stationary crew2.any_up;
solve stationary crew2.mean_up;
solve invariants crew1;
solve reachability crew1;
solve matrices crew1;`,
  },
  {
    id: "repair_sensitivity",
    group: "7·16회 — 정상상태·민감도",
    name: "정상상태 · 평균 수리시간 10 vs 20",
    note: "0.909091 vs 0.833333",
    code: `// 평균 수리시간을 바꿔 장기 가용도 비교
param fail_mean = 100;

net repair10 {
    place Up tokens 1;
    place Down tokens 0;
    timed Fail   { in Up; out Down; mean fail_mean; }
    timed Repair { in Down; out Up; mean 10; }
    reward avail = P{ #Up == 1 };
}
net repair20 {
    place Up tokens 1;
    place Down tokens 0;
    timed Fail   { in Up; out Down; mean fail_mean; }
    timed Repair { in Down; out Up; mean 20; }
    reward avail = P{ #Up == 1 };
}
solve stationary repair10.avail;
solve stationary repair20.avail;`,
  },
  {
    id: "sweep_repair",
    group: "7·16회 — 정상상태·민감도",
    name: "민감도 분석 · 수리시간 sweep (장비 1대 vs 2대)",
    note: "가용도 = 100/(100+mean), 2대 모델은 인력 경합으로 더 낮음",
    code: `// param을 연속으로 바꿔 정상상태 지표의 민감도를 본다(sweep).
// 수리인력 모델은 read arc로 표현했다(토큰을 소비하지 않는 테스트 arc).
param repair_mean = 10;

net single {
    place Up tokens 1;
    place Down tokens 0;
    timed Fail   { in Up;    out Down; mean 100; }
    timed Repair { in Down;  out Up;   mean repair_mean; }
    reward avail = P{ #Up == 1 };
}
net crew1 {
    place Up tokens 2;
    place Down tokens 0;
    place Crew tokens 1;
    timed Fail   { in Up; out Down; mean 100; server infinite; }
    timed Repair { in Down; out Up; read Crew; mean repair_mean; }
    reward any_up = P{ #Up > 0 };
}
solve sweep stationary single.avail over repair_mean from 5 to 30 step 5;
solve sweep stationary crew1.any_up over repair_mean from 5 to 30 step 5;`,
  },
  {
    id: "branch_priority",
    group: "3·6회 — 즉시 전이·CTMC",
    name: "즉시 전이 · 가중치 분기와 우선순위 (+ 도달그래프)",
    note: "1/4·3/4 분기, 우선순위가 가중치를 무시",
    code: `// 같은 우선순위에서는 가중치 비율로 분기한다(1/4 : 3/4).
net branch {
    place Start tokens 1;
    place A tokens 0;
    place B tokens 0;
    immediate GoA { in Start; out A; weight 1; }
    immediate GoB { in Start; out B; weight 3; }
    reward pa = P{ #A == 1 };
    reward pb = P{ #B == 1 };
}
// 우선순위가 높은 쪽이 활성이면 그 경로로 간다(가중치 무시).
net prio {
    place Start tokens 1;
    place A tokens 0;
    place B tokens 0;
    immediate GoA { in Start; out A; weight 9; priority 1; }
    immediate GoB { in Start; out B; weight 1; priority 2; }
    reward pa = P{ #A == 1 };
    reward pb = P{ #B == 1 };
}
solve stationary branch.pa;
solve stationary branch.pb;
solve stationary prio.pa;
solve stationary prio.pb;
solve reachability branch;`,
  },
  {
    id: "mtta",
    group: "11회 — 흡수·MTTA",
    name: "흡수 모델과 평균 흡수시간 (MTTA)",
    note: "경쟁 고장이 있는 생존 모델",
    code: `// 치명 고장(Fail→Dead, 흡수)과 수리 가능 고장(Crash→Down)이 경쟁한다.
net survivor {
    place Up tokens 1;
    place Down tokens 0;
    place Dead tokens 0;
    timed Fail   { in Up; out Dead; mean 100; }
    timed Crash  { in Up; out Down; rate 0.001; }
    timed Repair { in Down; out Up; mean 10; }
    reward alive = P{ #Up == 1 };
}
solve transient survivor.alive at [10, 100, 1000];
solve mtta survivor;`,
  },
  {
    id: "simulation_ci",
    group: "12·13회 — 시뮬레이션",
    name: "시뮬레이션 · 반복실행 CI vs 해석해",
    note: "오차막대(95% CI)가 해석 곡선을 감싸는지 확인",
    code: `// 몬테카를로 시뮬레이션과 해석해를 나란히 놓고 비교한다.
// 과도: 독립 반복 실행(reps) + t-분포 95% 신뢰구간.
// 정상상태: warm-up 제거 후 batch means.
// seed를 고정하면 결과가 재현된다.
net single {
    place Up tokens 1;
    place Down tokens 0;
    timed Fail   { in Up;    out Down; mean 100; }
    timed Repair { in Down;  out Up;   mean 10;  }
    reward avail = P{ #Up == 1 };
}
solve simulate transient single.avail at [1, 5, 10, 20, 50, 100, 200] reps 1000 seed 42;
solve simulate stationary single.avail warmup 2000 batches 30 batchlen 500 seed 42;
solve transient single.avail at [1, 5, 10, 20, 50, 100, 200];
solve stationary single.avail;`,
  },
  {
    id: "erlang",
    group: "14회 — 지수 vs Erlang",
    name: "지수 수리 vs Erlang(2단계) 수리",
    note: "같은 평균 10h, 시점별 완료확률 비교",
    code: `// 평균 10시간의 지수 수리와 5+5시간 2단계(Erlang-2) 수리 비교.
// 고장 상태에서 시작하고 수리 완료(Done)에서 멈춘다.
net exp_fix {
    place Broken tokens 1;
    place Done tokens 0;
    timed Fix { in Broken; out Done; mean 10; }
    reward done = P{ #Done == 1 };
}
net erlang_fix {
    place Broken tokens 1;
    place Phase tokens 0;
    place Done tokens 0;
    timed Step1 { in Broken; out Phase; mean 5; }
    timed Step2 { in Phase;  out Done;   mean 5; }
    reward done = P{ #Done == 1 };
}
solve transient exp_fix.done at [5, 10, 20];
solve transient erlang_fix.done at [5, 10, 20];`,
  },
  {
    id: "mm12",
    group: "15회 — 유한 대기열",
    name: "유한 대기열 M/M/1/2",
    note: "만원 0.262295 · 평균 0.852459 · 처리율 0.590164",
    code: `// 용량 2(서비스 중 포함). 도착은 guard로 만원 차단, 서비스는 싱크로 빠진다.
net mm12 {
    place Sys tokens 0;
    timed Arrive { out Sys; rate 0.8; guard #Sys < 2; }
    timed Serve  { in Sys; mean 1; }
    reward full       = P{ #Sys == 2 };
    reward mean_n     = E{ #Sys };
    reward throughput = E{ rate(Serve) };
}
solve stationary mm12.full;
solve stationary mm12.mean_n;
solve stationary mm12.throughput;`,
  },
  {
    id: "comprehensive_repair",
    group: "17회 — 종합 예제 ① 공유 수리",
    name: "종합 ① · 수리 인력 추가의 효과 (전 과정)",
    note: "0.983607→0.991736, 원인은 동시 수리",
    code: `// 종합 예제 ①(17회차): 수리 인력을 한 명 더 배치하면 가용도가 얼마나 바뀌는가?
// 기준 crew1: 인력 1명 — 두 건이 동시에 수리되지 않는다.
// 비교 crew2: 인력 2명 — 두 장비가 모두 고장 나도 두 건이 병렬로 수리된다.
// 기대 결과: any_up 0.983607 → 0.991736, mean_up 1.803279 → 1.818182.
param fail_mean = 100;
param repair_mean = 10;

net crew1 {
    place Up tokens 2;
    place Down tokens 0;
    place Crew tokens 1;
    timed Fail   { in Up; out Down; mean fail_mean; server infinite; }
    timed Repair { in Down, Crew; out Up, Crew; mean repair_mean; }
    reward any_up = P{ #Up > 0 };
    reward mean_up = E{ #Up };
}
net crew2 {
    place Up tokens 2;
    place Down tokens 0;
    place Crew tokens 2;
    timed Fail   { in Up; out Down; mean fail_mean; server infinite; }
    timed Repair { in Down, Crew; out Up, Crew; mean repair_mean; server infinite; }
    reward any_up = P{ #Up > 0 };
    reward mean_up = E{ #Up };
}
// 정확 해석: 두 모델의 정상상태 지표
solve stationary crew1.any_up;
solve stationary crew1.mean_up;
solve stationary crew2.any_up;
solve stationary crew2.mean_up;
// 구조 확인: 불변량(#Up + #Down = 2, #Crew 보존)과 도달 그래프·행렬
solve invariants crew1;
solve reachability crew1;
solve matrices crew1;
// 시뮬레이션 교차 검증: crew1의 평균 작동 대수(신뢰구간이 해석값을 감싸는지)
solve simulate stationary crew1.mean_up warmup 5000 batches 30 batchlen 500 seed 17;`,
  },
  {
    id: "capacity_choice",
    group: "18회 — 종합 예제 ② 용량 선택",
    name: "종합 ② · 대기열 용량 선택 (K=1·2·3)",
    note: "만원 0.4444/0.2623/0.1734 → 목표 20% 미만: K=3",
    code: `// 종합 예제 ②(18회차): 차단 확률 목표(만원 20% 미만)를 만족하는 최소 용량 고르기.
// M/M/1/K, 도착률 λ=0.8/h, 서비스율 μ=1/h (ρ=0.8). 도착률·서비스율은 고정한다.
// 만원 확률 π_K = (1-ρ)ρ^K/(1-ρ^(K+1)):
//   K=1 → 0.444444, K=2 → 0.262295, K=3 → 0.173442.
// 결론: 목표 20% 미만을 만족하는 최소 용량은 K=3.
param arr = 0.8;

net mm11 {
    place Sys tokens 0;
    timed Arrive { out Sys; rate arr; guard #Sys < 1; }
    timed Serve  { in Sys; mean 1; }
    reward full       = P{ #Sys == 1 };
    reward mean_n     = E{ #Sys };
    reward throughput = E{ rate(Serve) };
}
net mm12 {
    place Sys tokens 0;
    timed Arrive { out Sys; rate arr; guard #Sys < 2; }
    timed Serve  { in Sys; mean 1; }
    reward full       = P{ #Sys == 2 };
    reward mean_n     = E{ #Sys };
    reward throughput = E{ rate(Serve) };
}
net mm13 {
    place Sys tokens 0;
    timed Arrive { out Sys; rate arr; guard #Sys < 3; }
    timed Serve  { in Sys; mean 1; }
    reward full       = P{ #Sys == 3 };
    reward mean_n     = E{ #Sys };
    reward throughput = E{ rate(Serve) };
}
solve stationary mm11.full;
solve stationary mm11.mean_n;
solve stationary mm11.throughput;
solve stationary mm12.full;
solve stationary mm12.mean_n;
solve stationary mm12.throughput;
solve stationary mm13.full;
solve stationary mm13.mean_n;
solve stationary mm13.throughput;
// 시뮬레이션 교차 검증: K=3의 만원 확률
solve simulate stationary mm13.full warmup 5000 batches 30 batchlen 1000 seed 18;`,
  },
];
