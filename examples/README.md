# 예제 갤러리 — 강의 회차별 매핑

모든 예제는 웹 앱 프리셋과 동일한 내용이며, `cargo test`의 golden 테스트가
기준값(허용오차 1e-6)을 검증한다.

| 예제 | 회차 | 주제 | 확인할 기준값 |
|---|---|---|---|
| [curve_up.srn](curve_up.srn) | 1 | 작동 시작 가용도 곡선 | 수렴값 10/11 = 0.909091 |
| [curve_down.srn](curve_down.srn) | 1 | 고장 시작 가용도 곡선 | t=10 → 0.606481 |
| [integral_down.srn](integral_down.srn) | 10 | 시점값과 누적 기대 가동시간 | ∫₀¹⁰ → 3.577447 |
| [two_machines.srn](two_machines.srn) | 4·5·8·9 | 공유 수리인력, 도달그래프·불변량·행렬 | 0.983607/1.803279 vs 0.991736/1.818182 |
| [repair_sensitivity.srn](repair_sensitivity.srn) | 7 | 평균 수리시간 10 vs 20 | 0.909091 vs 0.833333 |
| [sweep_repair.srn](sweep_repair.srn) | 16 | 민감도 sweep, read arc | 100/(100+mean) 곡선 |
| [branch_priority.srn](branch_priority.srn) | 3·6 | 즉시 전이 가중치·우선순위 | 1/4·3/4 분기, 우선순위 무시 |
| [mtta.srn](mtta.srn) | 11 | 흡수 모델과 평균 흡수시간 | MTTA = 101 |
| [simulation.srn](simulation.srn) | 12·13 | 시뮬레이션 반복 CI·batch means | 95% CI가 해석값 0.909091 포함 |
| [erlang.srn](erlang.srn) | 14 | 평균이 같은 지수 vs Erlang-2 | 5/10/20h 완료확률 6값 |
| [mm12.srn](mm12.srn) | 15 | 유한 대기열 M/M/1/2 | 0.262295 · 0.852459 · 0.590164 |
| [comprehensive_repair.srn](comprehensive_repair.srn) | **17** | **종합 ① 공유 수리 — 인력 추가 효과** | 0.983607→0.991736, 원인=동시 수리 |
| [capacity_choice.srn](capacity_choice.srn) | **18** | **종합 ② 대기열 용량 선택 K=1·2·3** | 만원 0.4444/0.2623/0.1734 → 목표 20%: K=3 |

실행:

```sh
cargo run --release -p srn-cli -- run examples/comprehensive_repair.srn
cargo run --release -p srn-cli -- run examples/capacity_choice.srn
```

웹 앱의 예제 선택 상자도 같은 회차 그룹으로 묶여 있다.
