// Token Game — 공유 캔버스(netcanvas)의 플레이 모드 래퍼.
import type { NetOut, TokenGameState } from "./wasm";
import { createNetCanvas } from "./netcanvas";

export interface TokenGameView {
  render(net: NetOut, marking: number[], enabled: Set<string>, enabledGroup: Set<string>): void;
  /** 사용자가 옮긴 배치를 버리고 자동 배치로 되돌린다. */
  resetLayout(): void;
}

export function createTokenGame(
  svg: SVGSVGElement,
  onFire: (name: string) => void,
): TokenGameView {
  const canvas = createNetCanvas(svg, { onFire });
  return {
    render(net, marking, enabled, enabledGroup) {
      canvas.render(net, { mode: "play", marking, enabled, enabledGroup });
    },
    resetLayout() {
      canvas.resetLayout();
    },
  };
}

export function describeState(st: TokenGameState): { marking: string; sum: number } {
  return {
    marking: `(${st.marking.join(", ")})`,
    sum: st.marking.reduce((a, b) => a + b, 0),
  };
}
