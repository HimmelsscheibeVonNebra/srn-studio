// 캔버스 시계열 차트 — net.reward 계열별 선 그리기. x는 시간 또는 sweep param.
// 시뮬레이션 계열은 points에 hw(95% 신뢰구간 반폭)를 실어 오차막대를 그린다.

export interface SeriesPoint { t: number; v: number; hw?: number }

export interface Series {
  name: string;
  points: SeriesPoint[];
  /** x축 라벨(시간이 아닌 sweep param 등). */
  xLabel?: string;
}

const COLORS = ["#0f4c5c", "#1f9d55", "#b46a0a", "#7c4dbe", "#c23a5c"];

const tick = (lo: number, hi: number, i: number, n: number): number => {
  const step = (hi - lo) / n;
  const d = step >= 1 ? 0 : step >= 0.1 ? 1 : step >= 0.01 ? 2 : 4;
  return +(lo + i * step).toFixed(d);
};

export function drawChart(canvas: HTMLCanvasElement, series: Series[]): void {
  const ctx = canvas.getContext("2d")!;
  const W = canvas.width, H = canvas.height;
  const pad = { l: 58, r: 14, t: 16, b: 34 };
  ctx.clearRect(0, 0, W, H);
  if (!series.length) return;

  let tMin = Infinity, tMax = -Infinity, vMin = Infinity, vMax = -Infinity;
  for (const s of series)
    for (const p of s.points) {
      tMin = Math.min(tMin, p.t); tMax = Math.max(tMax, p.t);
      // 오차막대까지 포함해 y 범위를 잡는다
      vMin = Math.min(vMin, p.v - (p.hw ?? 0));
      vMax = Math.max(vMax, p.v + (p.hw ?? 0));
    }
  if (vMax - vMin < 1e-9) { vMin -= 0.5; vMax += 0.5; }
  if (tMax - tMin < 1e-9) tMax = tMin + 1;
  const X = (t: number) => pad.l + ((t - tMin) / (tMax - tMin)) * (W - pad.l - pad.r);
  const Y = (v: number) => H - pad.b - ((v - vMin) / (vMax - vMin)) * (H - pad.t - pad.b);

  ctx.strokeStyle = "#e2e8ee"; ctx.lineWidth = 1;
  for (let i = 0; i <= 5; i++) {
    const y = pad.t + (i / 5) * (H - pad.t - pad.b);
    ctx.beginPath(); ctx.moveTo(pad.l, y); ctx.lineTo(W - pad.r, y); ctx.stroke();
  }
  ctx.fillStyle = "#5b6b7a"; ctx.font = "11px Menlo, monospace";
  ctx.textAlign = "right";
  for (let i = 0; i <= 5; i++) {
    const v = tick(vMin, vMax, i, 5);
    ctx.fillText(String(v), pad.l - 6, H - pad.b - (i / 5) * (H - pad.t - pad.b) + 4);
  }
  ctx.textAlign = "center";
  for (let i = 0; i <= 6; i++) {
    const t = tick(tMin, tMax, i, 6);
    ctx.fillText(String(t), pad.l + (i / 6) * (W - pad.l - pad.r), H - pad.b + 16);
  }
  ctx.save();
  ctx.translate(12, (H - pad.b + pad.t) / 2); ctx.rotate(-Math.PI / 2);
  ctx.fillText("값", 0, 0); ctx.restore();
  ctx.fillText(series.find((s) => s.xLabel)?.xLabel ?? "시간 t", (pad.l + W - pad.r) / 2, H - 6);

  series.forEach((s, ci) => {
    const color = COLORS[ci % COLORS.length];
    ctx.strokeStyle = color; ctx.lineWidth = 2.2; ctx.beginPath();
    s.points.forEach((p, i) => (i ? ctx.lineTo(X(p.t), Y(p.v)) : ctx.moveTo(X(p.t), Y(p.v))));
    ctx.stroke();
    ctx.fillStyle = color;
    for (const p of s.points) { ctx.beginPath(); ctx.arc(X(p.t), Y(p.v), 2.4, 0, 7); ctx.fill(); }
    // 95% 신뢰구간 오차막대
    for (const p of s.points) {
      if (!p.hw || p.hw <= 0) continue;
      const x = X(p.t), y1 = Y(p.v - p.hw), y2 = Y(p.v + p.hw);
      ctx.strokeStyle = color; ctx.lineWidth = 1.2;
      ctx.beginPath(); ctx.moveTo(x, y1); ctx.lineTo(x, y2); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(x - 3, y1); ctx.lineTo(x + 3, y1); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(x - 3, y2); ctx.lineTo(x + 3, y2); ctx.stroke();
      ctx.fillStyle = color;
    }
  });
  let lx = pad.l + 6;
  ctx.font = "11px sans-serif"; ctx.textAlign = "left";
  series.forEach((s, ci) => {
    const color = COLORS[ci % COLORS.length];
    ctx.fillStyle = color; ctx.fillRect(lx, 4, 10, 8);
    ctx.fillStyle = "#1a2430";
    ctx.fillText(s.name, lx + 14, 12);
    lx += 28 + ctx.measureText(s.name).width + 8;
  });
}
