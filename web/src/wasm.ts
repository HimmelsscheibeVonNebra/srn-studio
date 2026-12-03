// srn-wasm 로더 — pkg는 빌드 시 crates/srn-wasm/pkg에서 직접 불러온다.
import init, { run_program as cjRunProgram, tg_state as cjTgState, tg_fire as cjTgFire } from "../../crates/srn-wasm/pkg/srn_wasm.js";

export type RunOut =
  | { kind: "transient"; net: string; reward: string; points: { t: number; v: number }[] }
  | { kind: "stationary"; net: string; reward: string; value: number }
  | { kind: "integral"; net: string; reward: string; from: number; to: number; value: number }
  | { kind: "mtta"; net: string; value: number }
  | { kind: "invariants"; net: string; invariants: { places: [string, number][]; initial_value: number }[] }
  | {
      kind: "reachability";
      net: string;
      places: string[];
      states: { marking: number[]; tangible: boolean; initial: boolean }[];
      edges: { from: number; to: number; transition: string; kind: string; value: number }[];
    }
  | {
      kind: "matrices";
      net: string;
      places: string[];
      transitions: string[];
      pre: number[][];
      post: number[][];
      incidence: number[][];
    }
  | {
      kind: "sweep";
      net: string;
      reward: string | null;
      param: string;
      solve_kind: "stationary" | "mtta";
      points: { x: number; v: number }[];
    }
  | {
      kind: "simtransient";
      net: string;
      reward: string;
      reps: number;
      points: { t: number; mean: number; hw: number }[];
    }
  | {
      kind: "simstationary";
      net: string;
      reward: string;
      warmup: number;
      batches: number;
      batchlen: number;
      mean: number;
      hw: number;
    }
  | { kind: "error"; solve: string; message: string };

export interface PlaceInfo { name: string; tokens: number }
export interface RewardInfo { name: string; agg: "P" | "E"; text: string }
export interface TransitionInfo {
  name: string; kind: "timed" | "immediate"; rate: number; mean: number; rate_given: boolean;
  weight: number; priority: number; server: "single" | "infinite";
  ins: [string, number][]; outs: [string, number][]; inhs: [string, number][]; reads: [string, number][];
  has_guard: boolean; guard_text: string;
}
export interface NetOut {
  name: string; places: PlaceInfo[]; transitions: TransitionInfo[]; rewards: RewardInfo[];
  layout: { places: [string, number, number][]; transitions: [string, number, number][]; width: number; height: number };
  state_count: number; tangible_count: number; has_immediate: boolean;
}
export interface SolveEcho {
  kind: string; net: string; reward?: string; times?: number[]; from?: number; to?: number; param?: string;
  reps?: number; seed?: number; warmup?: number; batches?: number; batchlen?: number;
}
export interface Output { ok: boolean; nets: NetOut[]; runs: RunOut[]; solves: SolveEcho[]; error: string | null }

export interface EnabledT { transition: string; kind: string; in_max_priority: boolean }
export interface TokenGameState { marking: number[]; place_names: string[]; enabled: EnabledT[]; vanishing: boolean }

export async function initEngine(): Promise<number> {
  const t0 = performance.now();
  await init();
  return (performance.now() - t0) / 1000;
}

export function runProgram(src: string): Output {
  return JSON.parse(cjRunProgram(src)) as Output;
}

export function tgState(src: string, marking: number[]): TokenGameState | { error: string } {
  return JSON.parse(cjTgState(src, JSON.stringify(marking)));
}

export function tgFire(src: string, marking: number[], transition: string): TokenGameState | { error: string } {
  return JSON.parse(cjTgFire(src, JSON.stringify(marking), transition));
}
