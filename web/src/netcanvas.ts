// Net 캔버스 — Token Game(플레이)과 그래픽 편집기가 공유하는 SVG 렌더러.
// 노드 드래그(위치 저장), 활성 전이 발화, 편집 모드에서는 노드/아크 선택과
// 연결 핸들 드래그로 아치 생성을 지원한다.
import type { NetOut } from "./wasm";
import { arcId, parseArcId, type ArcRole, type NodeKind, type NodeRef } from "./netmodel";

const SVGNS = "http://www.w3.org/2000/svg";
const PRIMARY = "#0f4c5c";
const ENABLED = "#1f9d55";
const SELECT = "#d98a04";
const STORE_KEY = "srn-studio-layout";

export type Selection =
  | { type: "node"; node: NodeRef }
  | { type: "arc"; id: string }
  | null;

export interface RenderOpts {
  mode: "play" | "edit";
  marking?: number[] | null;
  enabled?: Set<string>;
  enabledGroup?: Set<string>;
  selection?: Selection;
}

export interface CanvasHooks {
  onFire?(name: string): void;
  onSelect?(sel: Selection): void;
  /** 연결 핸들 드래그로 아치 생성 시도. true를 반환하면 생성된 것으로 본다. */
  onCreateArc?(from: NodeRef, to: NodeRef): boolean;
}

export interface NetCanvas {
  render(net: NetOut, opts: RenderOpts): void;
  resetLayout(): void;
}

function loadStore(): Record<string, Record<string, { x: number; y: number }>> {
  try {
    const v = JSON.parse(localStorage.getItem(STORE_KEY) ?? "{}");
    return typeof v === "object" && v ? v : {};
  } catch {
    return {};
  }
}

function el<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attrs: Record<string, string | number | undefined>,
  parent: Element,
): SVGElementTagNameMap[K] {
  const e = document.createElementNS(SVGNS, tag);
  for (const k in attrs) {
    const v = attrs[k];
    if (v !== undefined) e.setAttribute(k, String(v));
  }
  parent.appendChild(e);
  return e;
}

export function createNetCanvas(svg: SVGSVGElement, hooks: CanvasHooks): NetCanvas {
  const store = loadStore();
  let net: NetOut | null = null;
  let mode: "play" | "edit" = "play";
  // "p:이름" / "t:이름" → 현재 위치(자동 배치 + 사용자 오버라이드)
  const pos = new Map<string, { x: number; y: number }>();

  const keyOf = (kind: "p" | "t", name: string) => `${kind}:${name}`;

  function toSvg(clientX: number, clientY: number): { x: number; y: number } {
    const ctm = svg.getScreenCTM();
    if (!ctm) return { x: 0, y: 0 };
    const pt = new DOMPoint(clientX, clientY).matrixTransform(ctm.inverse());
    return { x: pt.x, y: pt.y };
  }

  const posOf = (kind: "p" | "t", name: string) =>
    pos.get(keyOf(kind, name)) ?? { x: (net?.layout.width ?? 460) / 2, y: (net?.layout.height ?? 260) / 2 };

  function drawArcs(arcsG: SVGGElement, hitG: SVGGElement | null, selection: Selection) {
    if (!net || !arcsG) return;
    arcsG.innerHTML = "";
    if (hitG) hitG.innerHTML = "";
    const draw = (
      from: { x: number; y: number }, to: { x: number; y: number },
      role: "in" | "out" | "inh" | "read", mult: number, id: string, hit: boolean,
    ) => {
      const inhibitor = role === "inh";
      const read = role === "read";
      const dx = to.x - from.x, dy = to.y - from.y;
      const d = Math.hypot(dx, dy) || 1;
      const r1 = inhibitor || read ? 34 : 26;
      const r2 = inhibitor || read ? 34 : 32;
      const x1 = from.x + (dx / d) * r1, y1 = from.y + (dy / d) * r1;
      const x2 = to.x - (dx / d) * r2, y2 = to.y - (dy / d) * r2;
      const selArc = selection?.type === "arc" && selection.id === id;
      el("line", {
        x1, y1, x2, y2,
        stroke: selArc ? SELECT : PRIMARY,
        "stroke-width": selArc ? 3 : 1.6,
        ...(inhibitor || read ? {} : { "marker-end": "url(#tg-arrow)" }),
      }, arcsG);
      if (inhibitor) {
        // inhibitor: 도착 지점에 빈 원
        const cx = to.x - (dx / d) * 24, cy = to.y - (dy / d) * 24;
        el("circle", {
          cx, cy, r: 5, fill: "#fff",
          stroke: selArc ? SELECT : PRIMARY, "stroke-width": 1.6,
        }, arcsG);
      }
      if (read) {
        // read arc: 전이 쪽 끝에 채운 원(테스트 arc 표기)
        const cx = to.x - (dx / d) * 24, cy = to.y - (dy / d) * 24;
        el("circle", {
          cx, cy, r: 5,
          fill: selArc ? SELECT : PRIMARY,
        }, arcsG);
      }
      if (mult > 1) {
        const t = el("text", {
          x: (x1 + x2) / 2 - 8, y: (y1 + y2) / 2 - 6, "font-size": 11,
          "font-weight": 700, fill: PRIMARY, "text-anchor": "middle",
        }, arcsG);
        t.textContent = String(mult);
      }
      // 편집 모드: 굵은 투명 폭으로 아크 클릭 영역 확보
      if (hit && hitG) {
        const h = el("line", {
          x1, y1, x2, y2, stroke: "transparent", "stroke-width": 14,
          "data-arc": id, style: "cursor:pointer",
        }, hitG);
        h.addEventListener("click", (ev) => {
          ev.stopPropagation();
          hooks.onSelect?.({ type: "arc", id });
        });
      }
    };
    for (const t of net.transitions) {
      const tp = posOf("t", t.name);
      for (const [pname, mult] of t.ins) {
        draw(posOf("p", pname), tp, "in", mult, arcId({ role: "in", place: pname, trans: t.name }), !!hitG);
      }
      for (const [pname, mult] of t.outs) {
        draw(tp, posOf("p", pname), "out", mult, arcId({ role: "out", place: pname, trans: t.name }), !!hitG);
      }
      for (const [pname, mult] of t.inhs) {
        draw(posOf("p", pname), tp, "inh", mult, arcId({ role: "inh", place: pname, trans: t.name }), !!hitG);
      }
      for (const [pname, mult] of t.reads) {
        draw(posOf("p", pname), tp, "read", mult, arcId({ role: "read", place: pname, trans: t.name }), !!hitG);
      }
    }
  }

  function attachNodeGestures(
    g: SVGGElement, k: string, posPt: { x: number; y: number },
    node: NodeRef, onClick: (() => void) | null,
    arcsG: SVGGElement, hitG: SVGGElement | null, selection: Selection,
  ) {
    let drag: { sx: number; sy: number; ox: number; oy: number; moved: boolean } | null = null;
    // 직전 제스처가 드래그였으면 다음 클릭 한 번을 무시한다.
    let justDragged = false;
    g.addEventListener("pointerdown", (ev) => {
      ev.preventDefault();
      try { g.setPointerCapture(ev.pointerId); } catch { /* 합성 이벤트 등 무시 */ }
      justDragged = false;
      drag = { sx: ev.clientX, sy: ev.clientY, ox: posPt.x, oy: posPt.y, moved: false };
    });
    g.addEventListener("pointermove", (ev) => {
      if (!drag || !net) return;
      const a = toSvg(drag.sx, drag.sy);
      const b = toSvg(ev.clientX, ev.clientY);
      if (Math.hypot(ev.clientX - drag.sx, ev.clientY - drag.sy) > 4) drag.moved = true;
      if (!drag.moved) return;
      posPt.x = Math.min(Math.max(drag.ox + b.x - a.x, 40), net.layout.width - 40);
      posPt.y = Math.min(Math.max(drag.oy + b.y - a.y, 30), net.layout.height - 30);
      g.setAttribute("transform", `translate(${posPt.x},${posPt.y})`);
      drawArcs(arcsG, hitG, selection);
    });
    const finish = () => {
      if (!drag || !net) { drag = null; return; }
      if (drag.moved) {
        (store[net.name] ??= {})[k] = { x: posPt.x, y: posPt.y };
        try { localStorage.setItem(STORE_KEY, JSON.stringify(store)); } catch { /* 무시 */ }
        justDragged = true;
      }
      drag = null;
    };
    g.addEventListener("pointerup", finish);
    g.addEventListener("pointercancel", finish);
    g.addEventListener("click", (ev) => {
      ev.stopPropagation();
      if (justDragged) { justDragged = false; return; }
      if (mode === "edit") hooks.onSelect?.({ type: "node", node });
      else if (onClick) onClick();
    });
  }

  /** 편집 모드 연결 핸들: 드래그로 다른 노드에 놓으면 onCreateArc. */
  function attachLinkHandle(
    handle: SVGCircleElement, from: NodeRef, overlay: SVGGElement,
    center: () => { x: number; y: number },
  ) {
    let band: SVGLineElement | null = null;
    handle.addEventListener("pointerdown", (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      try { handle.setPointerCapture(ev.pointerId); } catch { /* 무시 */ }
      const c = center();
      band = el("line", {
        x1: c.x, y1: c.y, x2: c.x, y2: c.y,
        stroke: SELECT, "stroke-width": 2, "stroke-dasharray": "6 4",
      }, overlay);
    });
    handle.addEventListener("pointermove", (ev) => {
      if (!band) return;
      const p = toSvg(ev.clientX, ev.clientY);
      band.setAttribute("x2", String(p.x));
      band.setAttribute("y2", String(p.y));
    });
    const finish = (ev: PointerEvent) => {
      if (!band) return;
      band.remove();
      band = null;
      const target = document.elementFromPoint(ev.clientX, ev.clientY)?.closest?.("[data-node-kind]");
      const kind = target?.getAttribute("data-node-kind") as NodeKind | null;
      const name = target?.getAttribute("data-node-name");
      if (!kind || !name) return;
      if (kind === from.kind || name === from.name) return; // 호환: 장소↔전이만
      hooks.onCreateArc?.(from, { kind, name });
    };
    handle.addEventListener("pointerup", finish);
    handle.addEventListener("pointercancel", () => { if (band) { band.remove(); band = null; } });
  }

  return {
    render(n, opts) {
      net = n;
      mode = opts.mode;
      const over = store[n.name] ?? {};
      pos.clear();
      for (const [name, x, y] of n.layout.places) {
        const o = over[`p:${name}`];
        pos.set(`p:${name}`, o ? { x: o.x, y: o.y } : { x, y });
      }
      for (const [name, x, y] of n.layout.transitions) {
        const o = over[`t:${name}`];
        pos.set(`t:${name}`, o ? { x: o.x, y: o.y } : { x, y });
      }

      svg.innerHTML = "";
      const L = n.layout;
      svg.setAttribute("viewBox", `0 0 ${L.width} ${L.height}`);
      const defs = el("defs", {}, svg);
      defs.innerHTML = `<marker id="tg-arrow" viewBox="0 0 10 10" refX="9" refY="5"
          markerWidth="7" markerHeight="7" orient="auto-start-reverse">
          <path d="M0,0 L10,5 L0,10 z" fill="${PRIMARY}"/></marker>`;
      const arcsG = el("g", {}, svg);
      const hitG = opts.mode === "edit" ? el("g", {}, svg) : null;
      const nodesG = el("g", {}, svg);
      const overlay = el("g", {}, svg);
      drawArcs(arcsG, hitG, opts.selection ?? null);

      const placeTokens = new Map<string, number>(n.places.map((p) => [p.name, 0]));
      n.places.forEach((p, i) => placeTokens.set(p.name, opts.marking?.[i] ?? p.tokens));

      const enabled = opts.enabled ?? new Set<string>();
      const enabledGroup = opts.enabledGroup ?? new Set<string>();
      const isSel = (kind: NodeKind, name: string) =>
        opts.selection?.type === "node" && opts.selection.node.kind === kind && opts.selection.node.name === name;

      // 전이 막대
      for (const t of n.transitions) {
        const isOn = mode === "play" && enabledGroup.has(t.name);
        const p = posOf("t", t.name);
        const g = el("g", {
          "data-node-kind": "transition", "data-node-name": t.name,
          style: `cursor:${mode === "edit" ? "pointer" : isOn ? "pointer" : "grab"}`,
        }, nodesG);
        g.setAttribute("transform", `translate(${p.x},${p.y})`);
        if (isSel("transition", t.name)) {
          el("rect", {
            x: -12, y: -31, width: 24, height: 62, rx: 4,
            fill: "none", stroke: SELECT, "stroke-width": 2,
          }, g);
        }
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
        attachNodeGestures(g, keyOf("t", t.name), p, { kind: "transition", name: t.name },
          isOn ? () => hooks.onFire?.(t.name) : null, arcsG, hitG, opts.selection ?? null);
        if (mode === "edit") {
          const h = el("circle", {
            cx: 16, cy: -34, r: 6, fill: "#fff", stroke: SELECT, "stroke-width": 1.8,
            style: "cursor:crosshair",
          }, g);
          const diamond = el("rect", {
            x: 13.4, y: -36.6, width: 5.2, height: 5.2, fill: SELECT,
            transform: "rotate(45 16 -34)",
          }, g);
          void diamond;
          attachLinkHandle(h, { kind: "transition", name: t.name }, overlay, () => posOf("t", t.name));
        }
      }

      // 장소 원
      for (const pl of n.places) {
        const p = posOf("p", pl.name);
        const g = el("g", {
          "data-node-kind": "place", "data-node-name": pl.name, style: "cursor:grab",
        }, nodesG);
        g.setAttribute("transform", `translate(${p.x},${p.y})`);
        if (isSel("place", pl.name)) {
          el("circle", { cx: 0, cy: 0, r: 34.5, fill: "none", stroke: SELECT, "stroke-width": 2 }, g);
        }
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
        attachNodeGestures(g, keyOf("p", pl.name), p, { kind: "place", name: pl.name }, null,
          arcsG, hitG, opts.selection ?? null);
        if (mode === "edit") {
          const h = el("circle", {
            cx: 36, cy: 0, r: 6, fill: "#fff", stroke: SELECT, "stroke-width": 1.8,
            style: "cursor:crosshair",
          }, g);
          const diamond = el("rect", {
            x: 33.4, y: -2.6, width: 5.2, height: 5.2, fill: SELECT,
            transform: "rotate(45 36 0)",
          }, g);
          void diamond;
          attachLinkHandle(h, { kind: "place", name: pl.name }, overlay, () => posOf("p", pl.name));
        }
      }

      if (mode === "play") {
        for (const t of n.transitions) {
          if (enabled.has(t.name) && !enabledGroup.has(t.name)) {
            const p = posOf("t", t.name);
            el("text", {
              x: p.x, y: p.y - 32, "font-size": 10, fill: "#b46a0a", "text-anchor": "middle",
            }, nodesG).textContent = "우선순위 낮음";
          }
        }
      }

      // 빈 곳 클릭 → 선택 해제(편집 모드)
      if (opts.mode === "edit") {
        svg.addEventListener("click", () => hooks.onSelect?.(null));
      }
    },
    resetLayout() {
      if (!net) return;
      delete store[net.name];
      try { localStorage.setItem(STORE_KEY, JSON.stringify(store)); } catch { /* 무시 */ }
    },
  };
}

export { arcId, parseArcId };
export type { ArcRole, NodeKind, NodeRef };
