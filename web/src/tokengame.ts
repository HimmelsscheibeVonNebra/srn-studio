// Token Game — net을 SVG로 그리고 활성 전이 클릭으로 발화를 추적한다.
// 노드를 드래그해 배치를 편집할 수 있고, 위치는 localStorage에 net별로 저장된다.
import type { NetOut, TokenGameState } from "./wasm";

const SVGNS = "http://www.w3.org/2000/svg";
const PRIMARY = "#0f4c5c";
const ENABLED = "#1f9d55";
const STORE_KEY = "srn-studio-layout";

type Pt = { x: number; y: number };

function loadStore(): Record<string, Record<string, Pt>> {
  try {
    const v = JSON.parse(localStorage.getItem(STORE_KEY) ?? "{}");
    return typeof v === "object" && v ? v : {};
  } catch {
    return {};
  }
}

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

export interface TokenGameView {
  render(net: NetOut, marking: number[], enabled: Set<string>, enabledGroup: Set<string>): void;
  /** 사용자가 옮긴 배치를 버리고 자동 배치로 되돌린다. */
  resetLayout(): void;
}

export function createTokenGame(
  svg: SVGSVGElement,
  onFire: (name: string) => void,
): TokenGameView {
  const store = loadStore();
  let net: NetOut | null = null;
  // "p:이름" / "t:이름" → 현재 위치(자동 배치 + 사용자 오버라이드)
  const pos = new Map<string, Pt>();
  let arcsG: SVGGElement;

  const keyOf = (kind: "p" | "t", name: string) => `${kind}:${name}`;

  function buildPositions(): void {
    if (!net) return;
    const over = store[net.name] ?? {};
    const put = (list: [string, number, number][], kind: "p" | "t") => {
      for (const [name, x, y] of list) {
        const o = over[`${kind}:${name}`];
        pos.set(keyOf(kind, name), o ? { x: o.x, y: o.y } : { x, y });
      }
    };
    put(net.layout.places, "p");
    put(net.layout.transitions, "t");
  }

  const posOf = (kind: "p" | "t", name: string): Pt =>
    pos.get(keyOf(kind, name)) ?? { x: net!.layout.width / 2, y: net!.layout.height / 2 };

  function drawArcs(): void {
    if (!net || !arcsG) return;
    arcsG.innerHTML = "";
    const drawArc = (
      from: Pt, to: Pt, inhibitor: boolean, multiplicity: number,
    ) => {
      const dx = to.x - from.x, dy = to.y - from.y;
      const d = Math.hypot(dx, dy) || 1;
      const r1 = inhibitor ? 34 : 26;
      const r2 = inhibitor ? 34 : 32;
      const x1 = from.x + (dx / d) * r1, y1 = from.y + (dy / d) * r1;
      const x2 = to.x - (dx / d) * r2, y2 = to.y - (dy / d) * r2;
      el("line", {
        x1, y1, x2, y2, stroke: PRIMARY, "stroke-width": 1.6,
        ...(inhibitor ? {} : { "marker-end": "url(#tg-arrow)" }),
      }, arcsG);
      if (inhibitor) {
        const cx = to.x - (dx / d) * 24, cy = to.y - (dy / d) * 24;
        el("circle", { cx, cy, r: 5, fill: "#fff", stroke: PRIMARY, "stroke-width": 1.6 }, arcsG);
      }
      if (multiplicity > 1) {
        const t = el("text", {
          x: (x1 + x2) / 2 - 8, y: (y1 + y2) / 2 - 6, "font-size": 11,
          "font-weight": 700, fill: PRIMARY, "text-anchor": "middle",
        }, arcsG);
        t.textContent = String(multiplicity);
      }
    };
    for (const t of net.transitions) {
      const tp = posOf("t", t.name);
      for (const [pname] of t.ins) drawArc(posOf("p", pname), tp, false, 1);
      for (const [pname] of t.outs) drawArc(tp, posOf("p", pname), false, 1);
      for (const [pname, mult] of t.inhs) drawArc(posOf("p", pname), tp, true, mult);
    }
  }

  /** viewBox 좌표 ↔ 화면 좌표 배율 */
  function scale(): number {
    const rect = svg.getBoundingClientRect();
    if (!rect.width || !net) return 1;
    return net.layout.width / rect.width;
  }

  function attachDrag(
    g: SVGGElement, k: string, posPt: Pt,
    onClick: (() => void) | null,
  ) {
    let drag: { sx: number; sy: number; ox: number; oy: number; moved: boolean } | null = null;
    // 이 노드에서 직전 제스처가 드래그였으면 다음 클릭 한 번을 무시한다(드래그가 발화로 해석되는 것 방지).
    let justDragged = false;
    g.addEventListener("pointerdown", (ev) => {
      ev.preventDefault();
      try { g.setPointerCapture(ev.pointerId); } catch { /* 합성 이벤트 등 캡처 불가 시 무시 */ }
      justDragged = false;
      drag = { sx: ev.clientX, sy: ev.clientY, ox: posPt.x, oy: posPt.y, moved: false };
    });
    g.addEventListener("pointermove", (ev) => {
      if (!drag || !net) return;
      const s = scale();
      const nx = drag.ox + (ev.clientX - drag.sx) * s;
      const ny = drag.oy + (ev.clientY - drag.sy) * s;
      if (Math.hypot(ev.clientX - drag.sx, ev.clientY - drag.sy) > 4) drag.moved = true;
      if (!drag.moved) return;
      posPt.x = Math.min(Math.max(nx, 40), net.layout.width - 40);
      posPt.y = Math.min(Math.max(ny, 30), net.layout.height - 30);
      g.setAttribute("transform", `translate(${posPt.x},${posPt.y})`);
      drawArcs();
    });
    const finish = () => {
      if (!drag || !net) { drag = null; return; }
      if (drag.moved) {
        (store[net.name] ??= {})[k] = { x: posPt.x, y: posPt.y };
        try { localStorage.setItem(STORE_KEY, JSON.stringify(store)); } catch { /* 저장 실패는 무시 */ }
        justDragged = true;
      }
      drag = null;
    };
    g.addEventListener("pointerup", finish);
    g.addEventListener("pointercancel", finish);
    // 합성 click(자동화·보조기술)과 실제 클릭 모두 지원.
    if (onClick) {
      g.addEventListener("click", (ev) => {
        ev.stopPropagation();
        if (justDragged) { justDragged = false; return; }
        onClick();
      });
    }
  }

  return {
    render(n, marking, enabled, enabledGroup) {
      net = n;
      buildPositions();
      svg.innerHTML = "";
      const L = n.layout;
      svg.setAttribute("viewBox", `0 0 ${L.width} ${L.height}`);
      const defs = el("defs", {}, svg);
      defs.innerHTML = `<marker id="tg-arrow" viewBox="0 0 10 10" refX="9" refY="5"
          markerWidth="7" markerHeight="7" orient="auto-start-reverse">
          <path d="M0,0 L10,5 L0,10 z" fill="${PRIMARY}"/></marker>`;
      arcsG = el("g", {}, svg);
      const nodesG = el("g", {}, svg);
      drawArcs();

      const placeTokens = new Map<string, number>(n.places.map((p) => [p.name, 0]));
      n.places.forEach((p, i) => placeTokens.set(p.name, marking[i] ?? p.tokens));

      // 전이: timed=흰 막대, immediate=짙은 막대, 활성=초록. 노드는 (0,0) 기준으로 그리고 translate로 위치.
      for (const t of n.transitions) {
        const isOn = enabledGroup.has(t.name);
        const g = el("g", { style: `cursor:${isOn ? "pointer" : "grab"}` }, nodesG);
        const p = posOf("t", t.name);
        g.setAttribute("transform", `translate(${p.x},${p.y})`);
        const rect = el("rect", {
          x: -7, y: -26, width: 14, height: 52, rx: 2,
          fill: isOn ? ENABLED : t.kind === "immediate" ? "#0a3542" : "#fff",
          stroke: PRIMARY, "stroke-width": t.kind === "immediate" ? 1 : 1.8,
        }, g);
        if (isOn) rect.setAttribute("filter", "drop-shadow(0 0 3px rgba(31,157,85,0.6))");
        el("text", {
          x: 13, y: 5, "font-size": 12.5, "font-weight": 700,
          fill: isOn ? "#146a3a" : PRIMARY,
        }, g).textContent = t.name + (t.kind === "immediate" ? " ⚡" : "");
        attachDrag(g, keyOf("t", t.name), p, isOn ? () => onFire(t.name) : null);
      }

      // 장소: 원 + 토큰 점 + 이름
      for (const pl of n.places) {
        const p = posOf("p", pl.name);
        const g = el("g", { style: "cursor:grab" }, nodesG);
        g.setAttribute("transform", `translate(${p.x},${p.y})`);
        el("circle", { cx: 0, cy: 0, r: 30, fill: "#fff", stroke: PRIMARY, "stroke-width": 2 }, g);
        const k = placeTokens.get(pl.name) ?? 0;
        if (k === 1) {
          el("circle", { cx: 0, cy: 0, r: 7, fill: "#0f1e2e" }, g);
        } else if (k > 1) {
          const cnt = Math.min(k, 5);
          for (let i = 0; i < cnt; i++) {
            const ang = -Math.PI / 2 + (i * Math.PI * 2) / cnt;
            el("circle", { cx: 11 * Math.cos(ang), cy: 11 * Math.sin(ang), r: 6, fill: "#0f1e2e" }, g);
          }
          if (k > 5) {
            el("text", { x: 0, y: 4, "font-size": 13, "font-weight": 700, fill: "#0f1e2e", "text-anchor": "middle" }, g)
              .textContent = String(k);
          }
        }
        el("text", {
          x: 0, y: 47, "font-size": 12.5, "font-weight": 700,
          fill: "#0f1e2e", "text-anchor": "middle",
        }, g).textContent = pl.name;
        attachDrag(g, keyOf("p", pl.name), p, null);
      }

      // 비활성 immediate 표시(낮은 우선순위)
      for (const t of n.transitions) {
        if (enabled.has(t.name) && !enabledGroup.has(t.name)) {
          const p = posOf("t", t.name);
          el("text", {
            x: p.x, y: p.y - 32, "font-size": 10, fill: "#b46a0a", "text-anchor": "middle",
          }, nodesG).textContent = "우선순위 낮음";
        }
      }
    },
    resetLayout() {
      if (!net) return;
      delete store[net.name];
      try { localStorage.setItem(STORE_KEY, JSON.stringify(store)); } catch { /* 무시 */ }
    },
  };
}

export function describeState(st: TokenGameState): { marking: string; sum: number } {
  return {
    marking: `(${st.marking.join(", ")})`,
    sum: st.marking.reduce((a, b) => a + b, 0),
  };
}
