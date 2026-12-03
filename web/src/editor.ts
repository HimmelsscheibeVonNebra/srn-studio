// 그래픽 네트 편집기 — 편집 모델(EditProgram)을 조작하고 DSL로 되돌린다.
// 텍스트 편집기가 항상 원본: 모든 그래픽 조작은 즉시 DSL 재생성 → 재실행으로 이어진다.
import {
  arcId, freshName, IDENT_RE, parseArcId, parseEditProgram, toDsl,
  type ArcRole, type EditProgram, type EditTrans, type NodeRef,
} from "./netmodel";
import type { Selection } from "./netcanvas";

export interface GraphEditor {
  /** 현재 텍스트에서 모델을 다시 읽는다(실패 시 false). */
  setSource(src: string): boolean;
  /** 캔버스·속성 패널을 현재 상태로 다시 그린다(선택 유지). */
  renderCurrent(): void;
  select(sel: Selection): void;
  createArc(from: NodeRef, to: NodeRef): boolean;
}

export interface EditorHost {
  /** 캔버스 다시 그리기(선택 반영). */
  redraw(sel: Selection): void;
  /** 모델이 바뀌어 DSL이 갱신됨 — 호스트가 textarea를 교체하고 재실행한다. */
  onDslChanged(dsl: string): void;
  /** 사용자 안내 메시지(삭제 불가 사유 등). */
  notify(msg: string): void;
}

export function createGraphEditor(host: EditorHost): GraphEditor {
  let prog: EditProgram | null = null;
  let netIdx = 0;
  let sel: Selection = null;

  const net = () => prog?.nets[netIdx] ?? null;

  function findTrans(name: string): EditTrans | undefined {
    return net()?.trans.find((t) => t.name === name);
  }

  /** 보상식·가드 텍스트에서 #장소이름 / rate(전이이름) 참조 검사(삭제 방지용). */
  function refsInTexts(kind: "place" | "transition", name: string): string[] {
    const n = net();
    if (!n) return [];
    const out: string[] = [];
    const pat = kind === "place"
      ? new RegExp(`#${name}\\b`)
      : new RegExp(`rate\\(\\s*${name}\\s*\\)`);
    for (const r of n.rewards) {
      if (pat.test(r.text)) out.push(`reward ${r.name}`);
    }
    for (const t of n.trans) {
      if (t.guard && pat.test(t.guard)) out.push(`${t.name}의 guard`);
    }
    return out;
  }

  function commit() {
    if (!prog) return;
    host.onDslChanged(toDsl(prog));
  }

  function panelRow(label: string, input: HTMLElement): HTMLElement {
    const row = document.createElement("div");
    row.className = "prop-row";
    const l = document.createElement("label");
    l.textContent = label;
    row.append(l, input);
    return row;
  }

  function numInput(value: number, onChange: (v: number) => void): HTMLInputElement {
    const inp = document.createElement("input");
    inp.type = "number";
    inp.step = "any";
    inp.value = String(value);
    inp.addEventListener("change", () => {
      const v = parseFloat(inp.value);
      if (Number.isFinite(v)) onChange(v);
    });
    return inp;
  }

  function nameInput(cur: string, exists: (n: string) => boolean, onChange: (n: string) => void): HTMLInputElement {
    const inp = document.createElement("input");
    inp.type = "text";
    inp.value = cur;
    inp.spellcheck = false;
    inp.addEventListener("change", () => {
      const v = inp.value.trim();
      if (!IDENT_RE.test(v)) { inp.value = cur; host.notify("이름은 영문자·숫자·_로 만들어야 합니다"); return; }
      if (v !== cur && exists(v)) { inp.value = cur; host.notify(`이름 ${v}은(는) 이미 있습니다`); return; }
      if (v !== cur) onChange(v);
    });
    return inp;
  }

  function delButton(onDelete: () => void): HTMLButtonElement {
    const b = document.createElement("button");
    b.className = "ghost danger";
    b.textContent = "삭제";
    b.addEventListener("click", onDelete);
    return b;
  }

  function renderPanel() {
    const props = document.getElementById("ed-props");
    if (!props) return;
    props.innerHTML = "";
    const n = net();
    if (!n) return;

    if (!sel) {
      const d = document.createElement("div");
      d.className = "hint";
      d.textContent = "노드나 아치를 클릭하면 속성이 여기에 나타납니다. ◇ 핸들을 다른 노드로 끌면 아치가 연결됩니다.";
      props.append(d);
      return;
    }

    if (sel.type === "node" && sel.node.kind === "place") {
      const selName = sel.node.name;
      const p = n.places.find((x) => x.name === selName);
      if (!p) { sel = null; renderPanel(); return; }
      props.append(panelRow("이름", nameInput(p.name,
        (v) => net()?.places.some((x) => x.name === v) ?? false,
        (v) => renamePlace(p.name, v))));
      props.append(panelRow("초기 토큰", numInput(p.tokens, (v) => {
        p.tokens = Math.max(0, Math.round(v));
        commit();
      })));
      props.append(delButton(() => removePlace(p.name)));
      return;
    }

    if (sel.type === "node" && sel.node.kind === "transition") {
      const t = findTrans(sel.node.name);
      if (!t) { sel = null; renderPanel(); return;
      }
      props.append(panelRow("이름", nameInput(t.name,
        (v) => net()?.trans.some((x) => x.name === v) ?? false,
        (v) => renameTrans(t.name, v))));
      if (t.kind === "timed") {
        if (t.rateGiven) {
          props.append(panelRow("rate (1/시간)", numInput(1 / t.mean, (v) => {
            if (v > 0) { t.mean = 1 / v; commit(); }
          })));
        } else {
          props.append(panelRow("mean (평균 지연)", numInput(t.mean, (v) => {
            if (v > 0) { t.mean = v; commit(); }
          })));
        }
        const sel2 = document.createElement("select");
        for (const [v, label] of [["single", "single — 활성이면 rate 고정"], ["infinite", "infinite — 활성 차수 비례"]] as const) {
          const o = document.createElement("option");
          o.value = v; o.textContent = label;
          sel2.append(o);
        }
        sel2.value = t.server;
        sel2.addEventListener("change", () => { t.server = sel2.value as EditTrans["server"]; commit(); });
        props.append(panelRow("server", sel2));
        const flip = document.createElement("button");
        flip.className = "ghost";
        flip.textContent = t.rateGiven ? "mean으로 바꾸기" : "rate로 바꾸기";
        flip.addEventListener("click", () => { t.rateGiven = !t.rateGiven; commit(); });
        props.append(flip);
      } else {
        props.append(panelRow("weight", numInput(t.weight, (v) => { t.weight = v; commit(); })));
        props.append(panelRow("priority", numInput(t.priority, (v) => { t.priority = Math.round(v); commit(); })));
      }
      const g = document.createElement("input");
      g.type = "text";
      g.spellcheck = false;
      g.value = t.guard;
      g.placeholder = "예: #Sys < 2";
      g.addEventListener("change", () => { t.guard = g.value.trim(); commit(); });
      props.append(panelRow("guard", g));
      props.append(delButton(() => removeTrans(t.name)));
      return;
    }

    if (sel.type === "arc") {
      const a = parseArcId(sel.id);
      if (!a) { sel = null; renderPanel(); return; }
      const t = findTrans(a.trans);
      if (!t) { sel = null; renderPanel(); return; }
      const list = a.role === "in" ? t.ins : a.role === "out" ? t.outs : a.role === "inh" ? t.inhs : t.reads;
      const arc = list.find((x) => x.place === a.place);
      if (!arc) { sel = null; renderPanel(); return; }

      const head = document.createElement("div");
      head.className = "prop-title";
      head.textContent = a.role === "out"
        ? `${a.trans} → ${a.place} (출력)`
        : a.role === "in"
          ? `${a.place} → ${a.trans} (입력)`
          : a.role === "inh"
            ? `${a.place} ⇢ ${a.trans} (inhibitor)`
            : `${a.place} ⇒ ${a.trans} (read)`;
      props.append(head);
      props.append(panelRow("다중성", numInput(arc.mult, (v) => {
        arc.mult = Math.max(1, Math.round(v));
        commit();
      })));
      const roleSel = document.createElement("select");
      for (const [v, label] of [["in", "입력 (장소→전이)"], ["out", "출력 (전이→장소)"], ["inh", "inhibitor"], ["read", "read (테스트)"]] as const) {
        const o = document.createElement("option");
        o.value = v; o.textContent = label;
        roleSel.append(o);
      }
      roleSel.value = a.role;
      roleSel.addEventListener("change", () => setArcRole(a.trans, a.place, a.role, roleSel.value as ArcRole));
      props.append(panelRow("역할", roleSel));
      const id = sel.type === "arc" ? sel.id : "";
      props.append(delButton(() => removeArcById(id)));
      return;
    }
  }

  /* ---------- 구조 변경 ---------- */

  function renamePlace(oldName: string, newName: string) {
    const n = net();
    if (!n) return;
    const p = n.places.find((x) => x.name === oldName);
    if (p) p.name = newName;
    for (const t of n.trans) {
      for (const list of [t.ins, t.outs, t.inhs]) {
        for (const a of list) if (a.place === oldName) a.place = newName;
      }
    }
    const re = new RegExp(`#${oldName}\\b`, "g");
    for (const r of n.rewards) r.text = r.text.replace(re, `#${newName}`);
    for (const t of n.trans) if (t.guard) t.guard = t.guard.replace(re, `#${newName}`);
    sel = { type: "node", node: { kind: "place", name: newName } };
    commit();
  }

  function renameTrans(oldName: string, newName: string) {
    const n = net();
    if (!n) return;
    const t = findTrans(oldName);
    if (t) t.name = newName;
    const re = new RegExp(`rate\\(\\s*${oldName}\\s*\\)`, "g");
    for (const r of n.rewards) r.text = r.text.replace(re, `rate(${newName})`);
    sel = { type: "node", node: { kind: "transition", name: newName } };
    commit();
  }

  function removePlace(name: string) {
    const refs = refsInTexts("place", name);
    if (refs.length) { host.notify(`${name}은(는) ${refs.join(", ")}에서 참조되어 지울 수 없습니다`); return; }
    const n = net();
    if (!n) return;
    n.places = n.places.filter((p) => p.name !== name);
    for (const t of n.trans) {
      t.ins = t.ins.filter((a) => a.place !== name);
      t.outs = t.outs.filter((a) => a.place !== name);
      t.inhs = t.inhs.filter((a) => a.place !== name);
    }
    sel = null;
    commit();
  }

  function removeTrans(name: string) {
    const refs = refsInTexts("transition", name);
    if (refs.length) { host.notify(`${name}은(는) ${refs.join(", ")}에서 참조되어 지울 수 없습니다`); return; }
    const n = net();
    if (!n) return;
    n.trans = n.trans.filter((t) => t.name !== name);
    sel = null;
    commit();
  }

  function removeArcById(id: string) {
    const a = parseArcId(id);
    const t = a && findTrans(a.trans);
    if (!a || !t) return;
    if (a.role === "in") t.ins = t.ins.filter((x) => x.place !== a.place);
    else if (a.role === "out") t.outs = t.outs.filter((x) => x.place !== a.place);
    else t.inhs = t.inhs.filter((x) => x.place !== a.place);
    sel = null;
    commit();
  }

  function setArcRole(trans: string, place: string, from: ArcRole, to: ArcRole) {
    const t = findTrans(trans);
    if (!t) return;
    const src = from === "in" ? t.ins : from === "out" ? t.outs : from === "inh" ? t.inhs : t.reads;
    const arc = src.find((x) => x.place === place);
    if (!arc) return;
    src.splice(src.indexOf(arc), 1);
    const dst = to === "in" ? t.ins : to === "out" ? t.outs : to === "inh" ? t.inhs : t.reads;
    const exist = dst.find((x) => x.place === place);
    if (exist) exist.mult += arc.mult;
    else dst.push(arc);
    sel = { type: "arc", id: arcId({ role: to, place, trans }) };
    commit();
  }

  /* ---------- 외부 인터페이스 ---------- */

  const api: GraphEditor = {
    setSource(src) {
      const r = parseEditProgram(src);
      if (!r.prog || r.error) return false;
      prog = r.prog;
      return true;
    },
    renderCurrent() {
      host.redraw(sel);
      renderPanel();
    },
    select(s) {
      sel = s;
      // 존재하지 않는 대상이면 버린다.
      if (s?.type === "node") {
        const n = net();
        const exists = s.node.kind === "place"
          ? n?.places.some((p) => p.name === s.node.name)
          : n?.trans.some((t) => t.name === s.node.name);
        if (!exists) sel = null;
      } else if (s?.type === "arc") {
        const a = parseArcId(s.id);
        const t = a && findTrans(a.trans);
        const list = a
          ? (a.role === "in" ? t?.ins : a.role === "out" ? t?.outs : a.role === "inh" ? t?.inhs : t?.reads)
          : undefined;
        if (!list || !list.some((x) => x.place === a!.place)) sel = null;
      }
      host.redraw(sel);
      renderPanel();
    },
    createArc(from, to) {
      const n = net();
      if (!n) return false;
      // 방향이 역할을 결정한다: 장소→전이 = in, 전이→장소 = out.
      const place = from.kind === "place" ? from.name : to.name;
      const trans = from.kind === "transition" ? from.name : to.name;
      if (!n.places.some((p) => p.name === place) || !findTrans(trans)) return false;
      const t = findTrans(trans)!;
      const exist = t.ins.find((x) => x.place === place);
      if (exist) { exist.mult += 1; }
      else t.ins.push({ place, mult: 1 });
      sel = { type: "arc", id: arcId({ role: "in", place, trans }) };
      commit();
      return true;
    },
  };

  // 툴바 버튼 연결
  const bind = (id: string, fn: () => void) => {
    const b = document.getElementById(id);
    b?.addEventListener("click", fn);
  };
  bind("ed-add-place", () => {
    const n = net();
    if (!n) return;
    const name = freshName(n, "P");
    n.places.push({ name, tokens: 0 });
    sel = { type: "node", node: { kind: "place", name } };
    commit();
  });
  bind("ed-add-timed", () => {
    const n = net();
    if (!n) return;
    const name = freshName(n, "T");
    n.trans.push({
      name, kind: "timed", mean: 10, rateGiven: false, weight: 1, priority: 1,
      server: "single", ins: [], outs: [], inhs: [], reads: [], guard: "",
    });
    sel = { type: "node", node: { kind: "transition", name } };
    commit();
  });
  bind("ed-add-imm", () => {
    const n = net();
    if (!n) return;
    const name = freshName(n, "I");
    n.trans.push({
      name, kind: "immediate", mean: 1, rateGiven: false, weight: 1, priority: 1,
      server: "single", ins: [], outs: [], inhs: [], reads: [], guard: "",
    });
    sel = { type: "node", node: { kind: "transition", name } };
    commit();
  });

  return api;
}
