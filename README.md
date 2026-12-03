# srn-studio

브라우저에서 바로 실행되는 확률적 페트리 넷(SPN/SRN) 교육용 분석 도구.
분석 엔진을 Rust로 작성해 WebAssembly로 컴파일하므로, 정적 파일 수백 킬로바이트만
로드하면 별도 설치·런타임 다운로드 없이 밀리초 단위에 결과를 얻습니다.

- **웹 앱**: <https://himmelsscheibevonnebra.github.io/srn-studio/>
- 라이선스: MIT

## 기능

- 자체 DSL(`.srn`)로 모델 정의 — 장소(place)·전이(transition)·guard·inhibitor·다중성
- 즉시 전이(immediate transition): 가중치 분기와 우선순위
- 정상상태 분포 — GTH(Grassmann–Taksar–Heyman) 알고리즘
- 과도 해석 — Jensen uniformization
- 보상식 `P{ ... }` / `E{ ... }`(시점 확률·기댓값), 누적 기대 보상(시간 적분)
- 흡수 마르코프 체인: 평균 흡수시간(MTTA), 극한 분포
- **도달성 그래프** — 전체 상태와 간선을 vanishing(점선)·tangible으로 구분해 시각화,
  간선에는 전이율 λ 또는 즉시 확률 p를 표기
- **구조 행렬** — Pre/Post/Incidence(C = Post − Pre) 행렬 뷰
- **시뮬레이션(DES)** — 상태공간과 무관하게 트라젝토리로 추정.
  과도는 독립 반복 실행 + t-분포 95% 신뢰구간, 정상상태는 warm-up 제거 + batch means.
  고정 seed로 재현 가능하며, 무한 상태공간 net(소스 전이)도 시뮬레이션은 동작한다
- **`solve sweep` 민감도 분석** — param을 연속으로 바꿔 지표 곡선 생성
- P-불변량(Martinez–Silva)
- **그래픽 네트 편집기** — 버튼으로 장소·전이 추가, ◇ 핸들을 끌어 아치 연결,
  클릭으로 속성(이름·토큰·mean/rate·weight·priority·server·guard·다중성·역할) 편집.
  모든 조작은 즉시 DSL 텍스트로 재직렬화되어 다시 실행된다 — 텍스트가 항상 원본
- Token Game — 활성 전이를 클릭해 발화를 따라가며 마킹 변화를 관찰,
  노드를 드래그해 배치를 편집(위치는 브라우저에 자동 저장)

수치 알고리즘은 공개 표준 문헌의 방법을 처음부터 구현한 것입니다(clean-room).
모든 예제는 강의 검산표의 기준값과 1e-6 오차 이내로 일치하는지
`cargo test`로 자동 검증됩니다(`crates/srn-core/tests/golden.rs`).

## 웹에서 사용하기

[웹 앱](https://himmelsscheibevonnebra.github.io/srn-studio/)을 열고
프리셋을 선택해 불러온 뒤 **실행** 버튼을 누릅니다. 왼쪽에서 DSL을 고쳐 쓰면
즉시 다시 계산할 수 있고, 오른쪽 아래에서 **Token Game**(활성 전이 클릭 발화)과
**그래픽 편집**(노드 추가·아치 연결·속성 편집 — 결과는 DSL로 되돌아간다)을
전환하며 쓸 수 있습니다.

## CLI

```sh
cargo run --release -p srn-cli -- run examples/repair_sensitivity.srn
cargo run --release -p srn-cli -- run examples/mm12.srn --json   # JSON 출력
```

## DSL 문법

```text
param fail_mean = 100;                 // 상수 매개변수

net 이름 {
    place Up tokens 1;                 // 장소와 초기 마킹

    timed Fail {                       // 시간 전이
        in Up;                         // 입력 아치(다중성: in 2*Up)
        out Down;                      // 출력 아치
        inh Busy;                      // inhibitor: Busy에 토큰이 있으면 비활성
        read Crew;                     // read 아치: 토큰을 소비하지 않는 활성 조건(테스트)
        mean 100;                      // 평균 발화 시간 (rate = 1/mean 와 병용)
        server infinite;               // single(기본) | infinite(활성 차수 비례)
        guard #Up > 0;                 // 발화 조건
    }
    immediate Go { in P; out Q; weight 3; priority 2; }   // 즉시 전이

    reward avail = P{ #Up == 1 };      // 보상식: #P는 마킹, rate(T)는 순간 발화율
    reward mean_up = E{ #Up };
}

solve transient  이름.avail at [1, 2, 5, 10, 20];   // 시점별 값
solve stationary 이름.avail;                        // 정상상태 값
solve integral  이름.avail from 0 to 10;           // 누적 기대 보상 ∫₀¹⁰
solve mtta      이름;                              // 평균 흡수시간
solve invariants 이름;                             // P-불변량
solve reachability 이름;                           // 도달성 그래프(상태·간선)
solve matrices 이름;                               // Pre/Post/Incidence 행렬
solve sweep stationary 이름.avail over PARAM from 5 to 30 step 5;  // 민감도
solve sweep mtta 이름 over PARAM at [50, 100, 200];
solve simulate transient 이름.avail at [10, 50, 200] reps 1000 seed 42;   // 몬테카를로+95% CI
solve simulate stationary 이름.avail warmup 2000 batches 30 batchlen 500; // batch means CI
```

표현식은 산술(`+ - * /`), 비교, 논리(`&& || !`), `min/max/abs`, 마킹 `#Place`,
순간 발화율 `rate(T)`를 지원합니다. 시간 단위는 무차원입니다(모델 관례를 따름).

예제는 [`examples/`](examples/) 디렉토리를 참고하세요 —
[예제 갤러리](examples/README.md)에서 강의 18회차 주제와 기준값까지 함께 정리되어 있고,
웹 앱의 예제 선택 상자도 같은 회차 그룹으로 묶여 있습니다.

## 개발

```sh
cargo test --workspace                                  # golden 테스트 포함
wasm-pack build crates/srn-wasm --target web --out-dir pkg
cd web && npm install && npm run build                  # web/dist 생성
npm run dev                                             # 개발 서버
```

저장소 구조:

```
crates/srn-core    # 순수 Rust 엔진 (모델·DSL·의미론·CTMC 구축·수치 해석)
crates/srn-cli     # 네이티브 CLI
crates/srn-wasm    # wasm-bindgen 바인딩 (JSON in/out)
web/               # Vite + vanilla TypeScript 웹 앱
examples/          # .srn 예제 (웹 프리셋과 동일)
```

CI(`.github/workflows/pages.yml`)는 `cargo test` → wasm-pack → vite 빌드 후
GitHub Pages에 배포합니다.
