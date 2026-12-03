// Token Game — net을 SVG로 그리고 활성 전이 클릭으로 발화를 추적한다.
import type { NetOut, TokenGameState } from "./wasm";

const SVGNS = "http://www.w3.org/2000/svg";
const PRIMARY = "#0f4c5c";
const ENABLED = "#1f9d55";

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
}

export function createTokenGame(
  svg: SVGSVGElement,
  onFire: (name: string) => void,
): TokenGameView {
  return {
    render(net, marking, enabled, enabledGroup) {
      svg.innerHTML = "";
      const L = net.layout;
      svg.setAttribute("viewBox", `0 0 ${L.width} ${L.height}`);
      const defs = el("defs", {}, svg);
      defs.innerHTML = `<marker id="tg-arrow" viewBox="0 0 10 10" refX="9" refY="5"
          markerWidth="7" markerHeight="7" orient="auto-start-reverse">
          <path d="M0,0 L10,5 L0,10 z" fill="${PRIMARY}"/></marker>`;

      const posOf = (name: string, kind: "place" | "transition") => {
        const list = kind === "place" ? L.places : L.transitions;
        const hit = list.find(([n]) => n === name);
        return hit ? { x: hit[1], y: hit[2] } : { x: L.width / 2, y: L.height / 2 };
      };
      const placeTokens = new Map<string, number>(net.places.map((p) => [p.name, 0]));
      net.places.forEach((p, i) => placeTokens.set(p.name, marking[i] ?? p.tokens));

      const drawArc = (
        from: { x: number; y: number }, to: { x: number; y: number },
        inhibitor: boolean, multiplicity: number,
      ) => {
        const dx = to.x - from.x, dy = to.y - from.y;
        const d = Math.hypot(dx, dy) || 1;
        const r1 = inhibitor ? 34 : 26; // 시작 여백
        const r2 = inhibitor ? 34 : 32; // 도착 여백
        const x1 = from.x + (dx / d) * r1, y1 = from.y + (dy / d) * r1;
        const x2 = to.x - (dx / d) * r2, y2 = to.y - (dy / d) * r2;
        const line = el("line", {
          x1, y1, x2, y2, stroke: PRIMARY, "stroke-width": 1.6,
          ...(inhibitor ? {} : { "marker-end": "url(#tg-arrow)" }),
        }, svg);
        if (inhibitor) {
          // inhibitor arc는 도착 지점에 빈 원
          const cx = to.x - (dx / d) * 24, cy = to.y - (dy / d) * 24;
          el("circle", { cx, cy, r: 5, fill: "#fff", stroke: PRIMARY, "stroke-width": 1.6 }, svg);
        }
        if (multiplicity > 1) {
          const mx = (x1 + x2) / 2 - 8, my = (y1 + y2) / 2 - 6;
          el("text", { x: mx, y: my, "font-size": 11, "font-weight": 700, fill: PRIMARY, "text-anchor": "middle" }, svg)
            .textContent = String(multiplicity);
        }
        void line;
      };

      // arc: place → transition (in), transition → place (out), inhibitor
      for (const t of net.transitions) {
        const tp = posOf(t.name, "transition");
        for (const [pname] of t.ins) drawArc(posOf(pname, "place"), tp, false, 1);
        for (const [pname] of t.outs) drawArc(tp, posOf(pname, "place"), false, 1);
        for (const [pname, mult] of t.inhs) drawArc(posOf(pname, "place"), tp, true, mult);
      }

      // 전이: timed=흰 막대, immediate=짙은 막대, 활성=초록
      for (const t of net.transitions) {
        const p = posOf(t.name, "transition");
        const isOn = enabledGroup.has(t.name);
        const g = el("g", { style: `cursor:${isOn ? "pointer" : "default"}` }, svg);
        const rect = el("rect", {
          x: p.x - 7, y: p.y - 26, width: 14, height: 52, rx: 2,
          fill: isOn ? ENABLED : t.kind === "immediate" ? "#0a3542" : "#fff",
          stroke: PRIMARY, "stroke-width": t.kind === "immediate" ? 1 : 1.8,
        }, g);
        if (isOn) {
          rect.addEventListener("click", () => onFire(t.name));
          rect.setAttribute("filter", "drop-shadow(0 0 3px rgba(31,157,85,0.6))");
        }
        el("text", {
          x: p.x + 13, y: p.y + 5, "font-size": 12.5, "font-weight": 700,
          fill: isOn ? "#146a3a" : PRIMARY,
        }, g).textContent = t.name + (t.kind === "immediate" ? " ⚡" : "");
      }

      // 장소: 원 + 토큰 점 + 이름
      for (const pl of net.places) {
        const p = posOf(pl.name, "place");
        el("circle", { cx: p.x, cy: p.y, r: 30, fill: "#fff", stroke: PRIMARY, "stroke-width": 2 }, svg);
        const k = placeTokens.get(pl.name) ?? 0;
        if (k === 1) {
          el("circle", { cx: p.x, cy: p.y, r: 7, fill: "#0f1e2e" }, svg);
        } else if (k > 1) {
          const rr = 6;
          const n = Math.min(k, 5);
          for (let i = 0; i < n; i++) {
            const ang = -Math.PI / 2 + (i * Math.PI * 2) / n;
            el("circle", { cx: p.x + 11 * Math.cos(ang), cy: p.y + 11 * Math.sin(ang), r: rr, fill: "#0f1e2e" }, svg);
          }
          if (k > 5) {
            el("text", { x: p.x, y: p.y + 4, "font-size": 13, "font-weight": 700, fill: "#0f1e2e", "text-anchor": "middle" }, svg)
              .textContent = String(k);
          }
        }
        el("text", {
          x: p.x, y: p.y + 47, "font-size": 12.5, "font-weight": 700,
          fill: "#0f1e2e", "text-anchor": "middle",
        }, svg).textContent = pl.name;
      }
      // 비활성 immediate 표시(낮은 우선순위)
      for (const t of net.transitions) {
        if (enabled.has(t.name) && !enabledGroup.has(t.name)) {
          const p = posOf(t.name, "transition");
          el("text", {
            x: p.x, y: p.y - 32, "font-size": 10, fill: "#b46a0a", "text-anchor": "middle",
          }, svg).textContent = "우선순위 낮음";
        }
      }
    },
  };
}

export function describeState(st: TokenGameState): { marking: string; sum: number } {
  return {
    marking: `(${st.marking.join(", ")})`,
    sum: st.marking.reduce((a, b) => a + b, 0),
  };
}
