// SRN Studio 메인 — 편집·실행·차트·Token Game 연결.
import { PRESETS } from "./presets";
import { initEngine, runProgram, tgState, tgFire } from "./wasm";
import type { NetOut } from "./wasm";
import { drawChart, type Series } from "./chart";
import { describeState } from "./tokengame";
import { renderReach, renderMatrices } from "./views";
import { createNetCanvas } from "./netcanvas";
import { createGraphEditor } from "./editor";

const $ = (id: string) => document.getElementById(id) as HTMLElement;
const editor = $("editor") as HTMLTextAreaElement;
const statusBox = $("engine-status"), runStatus = $("run-status");
const summary = $("summary");

let currentSrc = "";

/* ---------- 엔진 부팅 ---------- */
initEngine().then(
  (sec) => {
    statusBox.textContent = `엔진 준비 완료 (${sec.toFixed(1)}s)`;
    statusBox.className = "status ready";
  },
  (e) => {
    statusBox.textContent = "엔진 로드 실패";
    statusBox.className = "status error";
    console.error(e);
  },
);

/* ---------- 프리셋 (강의 회차별 그룹) ---------- */
{
  const sel = $("preset") as HTMLSelectElement;
  let curGroup = "";
  for (const p of PRESETS) {
    if (p.group !== curGroup) {
      curGroup = p.group;
      const og = document.createElement("optgroup");
      og.label = curGroup;
      sel.appendChild(og);
    }
    const o = document.createElement("option");
    o.value = p.id;
    o.textContent = p.name;
    sel.lastElementChild!.appendChild(o);
  }
  editor.value = PRESETS[0].code;
  $("btn-load").addEventListener("click", () => {
    const p = PRESETS.find((x) => x.id === sel.value);
    if (p) editor.value = p.code;
  });
}

/* ---------- 실행 ---------- */
function doRun() {
  const t0 = performance.now();
  currentSrc = editor.value.trim();
  if (!currentSrc) { runStatus.textContent = "모델을 입력하세요."; return; }
  const out = runProgram(currentSrc);
  render(out, performance.now() - t0);
}
$("btn-run").addEventListener("click", doRun);

function render(out: ReturnType<typeof runProgram>, dtMs: number) {
  if (!out.ok) {
    statusBox.textContent = "구문/컴파일 오류";
    statusBox.className = "status error";
    runStatus.textContent = "실행 실패";
    summary.textContent = out.error ?? "알 수 없는 오류";
    return;
  }
  statusBox.textContent = "엔진 준비 완료";
  statusBox.className = "status ready";

  const lines: string[] = [];
  for (const n of out.nets) {
    lines.push(
      `net ${n.name} — 장소 ${n.places.length} · 전이 ${n.transitions.length} · 도달 마킹 ${n.state_count}(tangible ${n.tangible_count})`,
    );
  }
  const series: Series[] = [];
  const scalars: string[] = [];
  const reachRuns: Extract<ReturnType<typeof runProgram>["runs"][number], { kind: "reachability" }>[] = [];
  const matrixRuns: Extract<ReturnType<typeof runProgram>["runs"][number], { kind: "matrices" }>[] = [];
  for (const r of out.runs) {
    switch (r.kind) {
      case "transient":
        series.push({ name: `${r.net}.${r.reward}`, points: r.points });
        for (const p of r.points) lines.push(`RESULT,${r.net},${r.reward},${fmt(p.t)},${fmt(p.v)}`);
        break;
      case "stationary":
        scalars.push(card(`${r.net}.${r.reward} (정상상태)`, fmt(r.value)));
        lines.push(`STATIONARY,${r.net},${r.reward},${fmt(r.value)}`);
        break;
      case "integral":
        scalars.push(card(`∫ ${r.net}.${r.reward} [${fmt(r.from)}..${fmt(r.to)}]`, fmt(r.value)));
        lines.push(`INTEGRAL,${r.net},${r.reward},${fmt(r.from)},${fmt(r.to)},${fmt(r.value)}`);
        break;
      case "mtta":
        scalars.push(card(`${r.net} 평균 흡수시간`, fmt(r.value)));
        lines.push(`MTTA,${r.net},${fmt(r.value)}`);
        break;
      case "invariants":
        for (const inv of r.invariants) {
          const terms = inv.places.map(([n, c]) => `${c}·${n}`).join(" + ");
          scalars.push(invCard(`${terms} = ${inv.initial_value}`));
          lines.push(`INVARIANT,${r.net},${terms} = ${inv.initial_value}`);
        }
        break;
      case "reachability": {
        reachRuns.push(r);
        const nv = r.states.filter((s) => !s.tangible).length;
        lines.push(`REACHABILITY,${r.net},${r.states.length}상태(vanishing ${nv}) · ${r.edges.length}간선`);
        break;
      }
      case "matrices":
        matrixRuns.push(r);
        lines.push(`MATRICES,${r.net},${r.places.length}×${r.transitions.length}`);
        break;
      case "sweep": {
        const label = r.reward ? `${r.net}.${r.reward}` : `${r.net} MTTA`;
        series.push({
          name: `${label} vs ${r.param}`,
          points: r.points.map((p) => ({ t: p.x, v: p.v })),
          xLabel: r.param,
        });
        for (const p of r.points) lines.push(`SWEEP,${r.net},${r.param},${fmt(p.x)},${fmt(p.v)}`);
        break;
      }
      case "simtransient":
        series.push({
          name: `${r.net}.${r.reward} (시뮬 ${r.reps}회)`,
          points: r.points.map((p) => ({ t: p.t, v: p.mean, hw: p.hw })),
        });
        for (const p of r.points) {
          lines.push(`SIM,${r.net},${r.reward},${fmt(p.t)},${fmt(p.mean)},${fmt(p.hw)},${r.reps}`);
        }
        break;
      case "simstationary":
        scalars.push(card(
          `${r.net}.${r.reward} 시뮬 정상상태 (${r.batches}×${fmt(r.batchlen)}, warm-up ${fmt(r.warmup)})`,
          `${fmt(r.mean)} ± ${fmt(r.hw)}`,
        ));
        lines.push(
          `SIMSTAT,${r.net},${r.reward},${fmt(r.warmup)},${r.batches},${fmt(r.batchlen)},${fmt(r.mean)},${fmt(r.hw)}`,
        );
        break;
      case "error":
        scalars.push(errCard(`${r.solve}: ${r.message}`));
        lines.push(`ERROR,${r.solve},${r.message}`);
        break;
    }
  }
  summary.textContent = lines.join("\n") || "solve 문이 없습니다.";
  runStatus.textContent = `완료 (${(dtMs < 1 ? dtMs.toFixed(2) : dtMs.toFixed(0))}ms)`;

  drawChart($("chart") as HTMLCanvasElement, series);
  $("chart-empty").style.display = series.length ? "none" : "flex";
  fillTable(series);
  const scalarsBox = $("scalars");
  scalarsBox.innerHTML = scalars.join("") || `<div class="scalar-card"><span class="k">해당 없음 — 이 프로그램에는 정상상태·적분·MTTA·불변량 solve가 없습니다.</span></div>`;

  // 도달성 그래프 · 구조 행렬 패널
  const reachView = $("reach-view");
  reachView.innerHTML = "";
  $("reach-head").hidden = reachRuns.length === 0;
  for (const r of reachRuns) renderReach(reachView, r);
  const matrixView = $("matrix-view");
  matrixView.innerHTML = "";
  $("matrix-head").hidden = matrixRuns.length === 0;
  for (const r of matrixRuns) renderMatrices(matrixView, r);

  // Token Game 갱신: 첫 번째 net. 편집 모드면 모델도 최신 텍스트로 다시 읽는다.
  if (mode === "edit") graphEditor.setSource(currentSrc);
  if (out.nets.length) setupTokenGame(out.nets[0]);
}

const fmt = (v: number) =>
  Math.abs(v) >= 1e15 || Number.isInteger(v) ? String(v) : String(+v.toFixed(9));
const card = (k: string, v: string) =>
  `<div class="scalar-card"><span class="k">${k}</span><span class="v">${v}</span></div>`;
const invCard = (text: string) => `<div class="scalar-card inv">${text}</div>`;
const errCard = (text: string) => `<div class="scalar-card err">${text}</div>`;

function fillTable(series: Series[]) {
  const tb = ($("result-table") as HTMLTableElement).querySelector("tbody")!;
  tb.innerHTML = "";
  let n = 0;
  for (const s of series)
    for (const p of s.points) {
      if (++n > 200) break;
      const tr = document.createElement("tr");
      const val = p.hw != null && p.hw > 0 ? `${String(p.v)} ±${String(p.hw)}` : String(p.v);
      const c = [s.name, String(p.t), val];
      for (const v of c) {
        const td = document.createElement("td");
        td.textContent = v;
        tr.appendChild(td);
      }
      tb.appendChild(tr);
    }
  $("result-table").hidden = n === 0;
  ($("chart") as HTMLCanvasElement).parentElement!.hidden = false;
  const btn = $("btn-asis") as HTMLButtonElement;
  btn.hidden = n === 0;
  btn.textContent = "표로 보기";
}

$("btn-asis").addEventListener("click", () => {
  const t = $("result-table") as HTMLTableElement;
  const showTable = t.hidden;
  t.hidden = !showTable;
  ($("chart") as HTMLCanvasElement).parentElement!.hidden = showTable;
  ($("btn-asis") as HTMLButtonElement).textContent = showTable ? "그래프로 보기" : "표로 보기";
});

/* ---------- Token Game · 그래픽 편집 ---------- */
let tgNet: NetOut | null = null;
let tgMarking: number[] = [];
const tgLog: string[] = [];
let mode: "play" | "edit" = "play";

const pnSvg = document.getElementById("pn-svg") as unknown as SVGSVGElement;
const canvas = createNetCanvas(pnSvg, {
  onFire: (name) => onFire(name),
  onSelect: (sel) => { if (mode === "edit") graphEditor.select(sel); },
  onCreateArc: (from, to) => (mode === "edit" ? graphEditor.createArc(from, to) : false),
});
const graphEditor = createGraphEditor({
  redraw: (sel) => { if (tgNet) canvas.render(tgNet, { mode: "edit", selection: sel }); },
  onDslChanged: (dsl) => { editor.value = dsl; doRun(); },
  notify: (msg) => { runStatus.textContent = msg; },
});

function setMode(m: "play" | "edit") {
  if (m === mode) return;
  if (m === "edit") {
    currentSrc = editor.value.trim();
    if (!graphEditor.setSource(currentSrc)) {
      statusBox.textContent = "그래픽 편집 불가 — DSL에 오류가 있습니다";
      statusBox.className = "status error";
      return;
    }
  }
  mode = m;
  $("mode-play").classList.toggle("on", m === "play");
  $("mode-edit").classList.toggle("on", m === "edit");
  $("tg-play").hidden = m === "edit";
  $("tg-edit").hidden = m !== "edit";
  if (!tgNet) doRun();
  else refreshNetView();
}
$("mode-play").addEventListener("click", () => setMode("play"));
$("mode-edit").addEventListener("click", () => setMode("edit"));

function setupTokenGame(net: NetOut) {
  tgNet = net;
  tgMarking = net.places.map((p) => p.tokens);
  tgLog.length = 0;
  refreshNetView();
}

function refreshNetView() {
  if (!tgNet) return;
  if (mode === "edit") graphEditor.renderCurrent();
  else refreshTGPlay();
}

function refreshTGPlay() {
  if (!tgNet || !currentSrc) return;
  const st = tgState(currentSrc, tgMarking);
  if ("error" in st) {
    $("tg-marking").textContent = "—";
    $("tg-sum").textContent = "—";
    return;
  }
  const enabled = new Set(st.enabled.map((e) => e.transition));
  const enabledGroup = new Set(st.enabled.filter((e) => e.in_max_priority).map((e) => e.transition));
  canvas.render(tgNet, { mode: "play", marking: st.marking, enabled, enabledGroup });
  const d = describeState(st);
  $("tg-marking").textContent = `M = ${d.marking}`;
  $("tg-sum").textContent = String(d.sum);
  const ol = $("tg-log");
  ol.innerHTML = "";
  for (const item of tgLog.slice(0, 20)) {
    const li = document.createElement("li");
    li.textContent = item;
    ol.appendChild(li);
  }
}

function onFire(name: string) {
  if (!currentSrc) return;
  const beforeSum = tgMarking.reduce((a, b) => a + b, 0);
  const st = tgFire(currentSrc, tgMarking, name);
  if ("error" in st) {
    tgLog.unshift(`✗ ${name}: ${st.error}`);
  } else {
    tgMarking = st.marking;
    const after = describeState(st);
    tgLog.unshift(
      `${tgLog.length + 1}. ${name} 발화 → ${after.marking} 합=${after.sum}${beforeSum !== after.sum ? " (⚠ 합 변화!)" : ""}`,
    );
  }
  refreshTGPlay();
}

$("tg-reset").addEventListener("click", () => {
  if (tgNet) setupTokenGame(tgNet);
});

$("tg-layout-reset").addEventListener("click", () => {
  canvas.resetLayout();
  refreshNetView();
});
