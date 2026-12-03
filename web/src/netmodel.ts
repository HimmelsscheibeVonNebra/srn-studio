// 그래픽 편집기의 내부 모델 — 엔진 실행 결과(NetOut·solve echo)에서 만들고
// DSL 텍스트로 되돌린다. 텍스트가 항상 원본(source of truth)이 되도록 한다.
import { runProgram } from "./wasm";
import type { NetOut, Output } from "./wasm";

export type NodeKind = "place" | "transition";
export interface NodeRef { kind: NodeKind; name: string }

export interface EditPlace { name: string; tokens: number }
export interface EditArc { place: string; mult: number }
export interface EditTrans {
  name: string;
  kind: "timed" | "immediate";
  mean: number; // rate 지정이면 1/rate
  rateGiven: boolean;
  weight: number;
  priority: number;
  server: "single" | "infinite";
  ins: EditArc[];
  outs: EditArc[];
  inhs: EditArc[];
  reads: EditArc[];
  guard: string;
}
export interface EditReward { name: string; agg: "P" | "E"; text: string }
export interface EditNet { name: string; places: EditPlace[]; trans: EditTrans[]; rewards: EditReward[] }
export interface EditSolve {
  kind: string; net: string; reward?: string; times?: number[]; from?: number; to?: number; param?: string;
  reps?: number; seed?: number; warmup?: number; batches?: number; batchlen?: number;
}
export interface EditProgram { nets: EditNet[]; solves: EditSolve[] }

/** 아치 id: "in|P|T" | "out|T|P" | "inh|P|T" | "read|P|T" — 역할과 양 끝이 결정한다. */
export type ArcRole = "in" | "out" | "inh" | "read";
export interface ArcEnds { role: ArcRole; place: string; trans: string }

export function arcId(a: ArcEnds): string {
  return a.role === "out" ? `out|${a.trans}|${a.place}` : `${a.role}|${a.place}|${a.trans}`;
}

export function parseArcId(id: string): ArcEnds | null {
  const [role, x, y] = id.split("|");
  if (role !== "in" && role !== "out" && role !== "inh" && role !== "read") return null;
  if (role === "out") return { role, trans: x, place: y };
  return { role, place: x, trans: y };
}

export function parseEditProgram(src: string): { prog: EditProgram | null; error?: string } {
  let out: Output;
  try {
    out = runProgram(src);
  } catch (e) {
    return { prog: null, error: String(e) };
  }
  if (!out.ok) return { prog: null, error: out.error ?? "구문 오류" };
  return { prog: fromOutput(out) };
}

export function fromOutput(out: Output): EditProgram {
  return {
    nets: out.nets.map((n: NetOut) => ({
      name: n.name,
      places: n.places.map((p) => ({ name: p.name, tokens: p.tokens })),
      trans: n.transitions.map((t) => ({
        name: t.name,
        kind: t.kind,
        mean: t.mean,
        rateGiven: t.rate_given,
        weight: t.weight,
        priority: t.priority,
        server: t.server,
        ins: t.ins.map(([p, m]) => ({ place: p, mult: m })),
        outs: t.outs.map(([p, m]) => ({ place: p, mult: m })),
        inhs: t.inhs.map(([p, m]) => ({ place: p, mult: m })),
        reads: t.reads.map(([p, m]) => ({ place: p, mult: m })),
        guard: t.guard_text,
      })),
      rewards: n.rewards.map((r) => ({ name: r.name, agg: r.agg, text: r.text })),
    })),
    solves: out.solves.map((s) => ({
      kind: s.kind, net: s.net, reward: s.reward, times: s.times, from: s.from, to: s.to, param: s.param,
      reps: s.reps, seed: s.seed, warmup: s.warmup, batches: s.batches, batchlen: s.batchlen,
    })),
  };
}

const num = (v: number): string => {
  if (!Number.isFinite(v)) return "0";
  if (Number.isInteger(v) && Math.abs(v) < 1e15) return String(v);
  return String(+v.toPrecision(10));
};

/** 모델을 DSL로 직렬화한다. param 추상화는 숫자 값으로 풀어진다. */
export function toDsl(p: EditProgram): string {
  const chunks: string[] = [];
  for (const n of p.nets) {
    const lines: string[] = [`net ${n.name} {`];
    for (const pl of n.places) {
      lines.push(`    place ${pl.name} tokens ${pl.tokens};`);
    }
    for (const t of n.trans) {
      lines.push(`    ${t.kind} ${t.name} {`);
      const arcLine = (kw: string, list: EditArc[]) => {
        if (list.length) {
          const s = list.map((a) => (a.mult === 1 ? a.place : `${a.mult}*${a.place}`)).join(", ");
          lines.push(`        ${kw} ${s};`);
        }
      };
      arcLine("in", t.ins);
      arcLine("out", t.outs);
      arcLine("inh", t.inhs);
      arcLine("read", t.reads);
      if (t.kind === "timed") {
        lines.push(t.rateGiven ? `        rate ${num(1 / t.mean)};` : `        mean ${num(t.mean)};`);
        if (t.server === "infinite") lines.push("        server infinite;");
      } else {
        if (t.weight !== 1) lines.push(`        weight ${num(t.weight)};`);
        if (t.priority !== 1) lines.push(`        priority ${t.priority};`);
      }
      if (t.guard) lines.push(`        guard ${t.guard};`);
      lines.push("    }");
    }
    for (const r of n.rewards) {
      lines.push(`    reward ${r.name} = ${r.agg}{ ${r.text} };`);
    }
    lines.push("}");
    chunks.push(lines.join("\n"));
  }
  for (const s of p.solves) {
    if (s.kind === "transient") {
      chunks.push(`solve transient ${s.net}.${s.reward} at [${(s.times ?? []).map(num).join(", ")}];`);
    } else if (s.kind === "stationary") {
      chunks.push(`solve stationary ${s.net}.${s.reward};`);
    } else if (s.kind === "integral") {
      chunks.push(`solve integral ${s.net}.${s.reward} from ${num(s.from ?? 0)} to ${num(s.to ?? 0)};`);
    } else if (s.kind === "sweep") {
      // at 목록 형태로 정규화. reward 유무로 stationary/mtta를 구분한다.
      chunks.push(s.reward
        ? `solve sweep stationary ${s.net}.${s.reward} over ${s.param} at [${(s.times ?? []).map(num).join(", ")}];`
        : `solve sweep mtta ${s.net} over ${s.param} at [${(s.times ?? []).map(num).join(", ")}];`);
    } else if (s.kind === "simulate-transient") {
      chunks.push(`solve simulate transient ${s.net}.${s.reward} at [${(s.times ?? []).map(num).join(", ")}]` +
        ` reps ${s.reps ?? 200}${s.seed != null ? ` seed ${s.seed}` : ""};`);
    } else if (s.kind === "simulate-stationary") {
      chunks.push(`solve simulate stationary ${s.net}.${s.reward}` +
        ` warmup ${num(s.warmup ?? 1000)} batches ${s.batches ?? 20} batchlen ${num(s.batchlen ?? 500)}` +
        `${s.seed != null ? ` seed ${s.seed}` : ""};`);
    } else {
      chunks.push(`solve ${s.kind} ${s.net};`);
    }
  }
  return chunks.join("\n\n") + "\n";
}

/** P1/T1… 자동 이름 — net 안에서 겹치지 않는 다음 번호를 찾는다. */
export function freshName(net: EditNet, prefix: string): string {
  const used = new Set<string>([
    ...net.places.map((p) => p.name),
    ...net.trans.map((t) => t.name),
  ]);
  for (let i = 1; ; i++) {
    const cand = `${prefix}${i}`;
    if (!used.has(cand)) return cand;
  }
}

export const IDENT_RE = /^[A-Za-z_][A-Za-z0-9_]*$/;
