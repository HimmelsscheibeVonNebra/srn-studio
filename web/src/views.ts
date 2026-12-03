// 도달성 그래프·구조 행렬 뷰 — 강의 4~6회차(도달그래프·incidence·불변량)용 시각화.
import type { RunOut } from "./wasm";

const SVGNS = "http://www.w3.org/2000/svg";
const PRIMARY = "#0f4c5c";
const IMM = "#b46a0a";
const VANISH = "#5b6b7a";

type ReachRun = Extract<RunOut, { kind: "reachability" }>;
type MatrixRun = Extract<RunOut, { kind: "matrices" }>;

function el<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attrs: Record<string, string | number>,
  parent: Element,
): SVGElementTagNameMap[K] {
  const e = document.createElementNS(SVGNS, tag);
  for (const k in attrs) e.setAttribute(k, String(attrs[k]));
  parent.appendChild(e);
  return e;
}

const fmtV = (v: number) => {
  if (v === 0) return "0";
  if (Math.abs(v) >= 1000 || Math.abs(v) < 0.001) return v.toExponential(1);
  const s = v >= 1 ? v.toFixed(2) : v.toFixed(4);
  return s.replace(/(\.\d*?)0+$/, "$1").replace(/\.$/, "");
};

/** 도달성 그래프를 BFS 깊이별 층 배치로 그린다. */
export function renderReach(container: HTMLElement, run: ReachRun): void {
  container.innerHTML = "";
  const n = run.states.length;

  // 초기 마킹에서의 BFS 깊이
  const depth = new Array<number>(n).fill(-1);
  const adj: number[][] = Array.from({ length: n }, () => []);
  for (const e of run.edges) adj[e.from].push(e.to);
  const init = run.states.findIndex((s) => s.initial);
  const q = [init >= 0 ? init : 0];
  depth[q[0]] = 0;
  for (let h = 0; h < q.length; h++) {
    for (const v of adj[q[h]]) if (depth[v] < 0) { depth[v] = depth[q[h]] + 1; q.push(v); }
  }
  // 도달 못 한 상태(역방향에서만 보이는 등)는 마지막 층에 붙인다.
  const maxDepth = Math.max(0, ...depth.map((d) => (d < 0 ? 0 : d)));
  for (let i = 0; i < n; i++) if (depth[i] < 0) depth[i] = maxDepth + 1;

  const levels: number[][] = [];
  for (let i = 0; i < n; i++) (levels[depth[i]] ??= []).push(i);

  const levelGap = 148;
  const rowGap = 64;
  const width = Math.max(560, 70 + (levels.length - 1) * levelGap + 90);
  const maxRows = Math.max(1, ...levels.map((l) => l.length));
  const height = Math.max(150, maxRows * rowGap + 58);
  const pos: { x: number; y: number }[] = new Array(n);
  levels.forEach((lv, d) => {
    const x = 70 + d * levelGap;
    lv.forEach((idx, i) => {
      pos[idx] = { x, y: 46 + (i + 0.5) * ((height - 64) / lv.length) };
    });
  });

  const svg = el("svg", { viewBox: `0 0 ${width} ${height}`, class: "reach", role: "img",
    "aria-label": `${run.net} 도달성 그래프` }, container);
  const defs = el("defs", {}, svg);
  defs.innerHTML = `
    <marker id="rk-t" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto-start-reverse">
      <path d="M0,0 L10,5 L0,10 z" fill="${PRIMARY}"/></marker>
    <marker id="rk-i" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto-start-reverse">
      <path d="M0,0 L10,5 L0,10 z" fill="${IMM}"/></marker>`;

  // 같은 (from,to) 쌍이 반복되면 평행하게 벌린다.
  const pairCount = new Map<string, number>();
  const pairSeen = new Map<string, number>();
  const R = 24; // 노드 반지름 + 여백
  for (const e of run.edges) {
    const key = `${e.from}>${e.to}`;
    pairCount.set(key, (pairCount.get(key) ?? 0) + 1);
  }
  const edgeEls: { e: ReachRun["edges"][number]; path: string; mid: { x: number; y: number } }[] = [];
  for (const e of run.edges) {
    const key = `${e.from}>${e.to}`;
    const seen = pairSeen.get(key) ?? 0;
    pairSeen.set(key, seen + 1);
    const total = pairCount.get(key)!;
    const a = pos[e.from], b = pos[e.to];
    const imm = e.kind === "immediate";
    let path: string, mid: { x: number; y: number };
    if (e.from === e.to) {
      path = `M ${a.x - 10} ${a.y - 17} C ${a.x - 34} ${a.y - 56}, ${a.x + 34} ${a.y - 56}, ${a.x + 10} ${a.y - 17}`;
      mid = { x: a.x, y: a.y - 46 };
    } else {
      const off = (seen - (total - 1) / 2) * 26;
      const dx = b.x - a.x, dy = b.y - a.y;
      const d = Math.hypot(dx, dy) || 1;
      const ux = dx / d, uy = dy / d;       // 단위벡터
      const px = -uy, py = ux;              // 수직
      const s = { x: a.x + ux * R + px * off, y: a.y + uy * R + py * off };
      const t = { x: b.x - ux * R + px * off, y: b.y - uy * R + py * off };
      const c = { x: (s.x + t.x) / 2 + px * off * 1.6, y: (s.y + t.y) / 2 + py * off * 1.6 };
      path = `M ${s.x} ${s.y} Q ${c.x} ${c.y} ${t.x} ${t.y}`;
      mid = { x: (s.x + 2 * c.x + t.x) / 4, y: (s.y + 2 * c.y + t.y) / 4 };
    }
    edgeEls.push({ e, path, mid });
    el("path", {
      d: path, fill: "none",
      stroke: imm ? IMM : PRIMARY, "stroke-width": 1.5,
      ...(imm ? { "stroke-dasharray": "5 3" } : {}),
      "marker-end": imm ? "url(#rk-i)" : "url(#rk-t)",
    }, svg);
  }

  for (const { e, mid } of edgeEls) {
    const label = `${e.transition} ${e.kind === "immediate" ? "p" : "λ"}=${fmtV(e.value)}`;
    const t = el("text", {
      x: mid.x, y: mid.y - 4, "font-size": 9.5, "font-weight": 600,
      fill: e.kind === "immediate" ? IMM : PRIMARY, "text-anchor": "middle",
      "paint-order": "stroke", stroke: "#fff", "stroke-width": 3,
    }, svg);
    t.textContent = label;
  }

  run.states.forEach((s, i) => {
    const p = pos[i];
    const g = el("g", {}, svg);
    el("circle", {
      cx: p.x, cy: p.y, r: 20,
      fill: s.tangible ? "#fff" : "#eef1f4",
      stroke: s.tangible ? PRIMARY : VANISH,
      "stroke-width": s.initial ? 2.6 : 1.6,
      ...(s.tangible ? {} : { "stroke-dasharray": "4 3" }),
    }, g);
    if (s.initial) el("circle", { cx: p.x, cy: p.y, r: 24.5, fill: "none", stroke: PRIMARY, "stroke-width": 1.2 }, g);
    const mstr = `(${s.marking.join(",")})`;
    const t = el("text", {
      x: p.x, y: p.y + 4, "font-size": mstr.length > 9 ? 8.6 : 10.5,
      "font-weight": 700, fill: "#0f1e2e", "text-anchor": "middle",
      "font-family": "Menlo, monospace",
    }, g);
    t.textContent = mstr;
  });

  const leg = el("text", { x: 12, y: height - 10, "font-size": 11, fill: "#5b6b7a" }, svg);
  leg.textContent =
    `M₀ = (${run.states.find((s) => s.initial)?.marking.join(",") ?? "…"}) 이중원 · 실선 간선 λ=전이율 · 점선(주황) p=즉시 확률 · 점선 노드 = vanishing`;
}

/** Pre/Post/Incidence 세 행렬을 나란히 놓는다. */
export function renderMatrices(container: HTMLElement, run: MatrixRun): void {
  container.innerHTML = "";
  const row = document.createElement("div");
  row.className = "matrix-row";
  const mk = (name: string, m: number[][]) => {
    const t = document.createElement("table");
    t.className = "mx";
    const cap = document.createElement("caption");
    cap.textContent = name;
    t.appendChild(cap);
    const thead = document.createElement("thead");
    const htr = document.createElement("tr");
    const corner = document.createElement("th");
    corner.textContent = "";
    htr.appendChild(corner);
    for (const tn of run.transitions) {
      const th = document.createElement("th");
      th.textContent = tn;
      htr.appendChild(th);
    }
    thead.appendChild(htr);
    t.appendChild(thead);
    const tb = document.createElement("tbody");
    run.places.forEach((pn, i) => {
      const tr = document.createElement("tr");
      const th = document.createElement("th");
      th.textContent = pn;
      tr.appendChild(th);
      for (const v of m[i]) {
        const td = document.createElement("td");
        td.textContent = String(v);
        tr.appendChild(td);
      }
      tb.appendChild(tr);
    });
    t.appendChild(tb);
    row.appendChild(t);
  };
  mk("Pre", run.pre);
  mk("Post", run.post);
  mk("C = Post − Pre", run.incidence);
  container.appendChild(row);
}
