/** A note as a loop without a seam: its end melts into its start, where the two waves agree best. */
export function seamless(y: Float32Array, rate: number): Float32Array {
  const fade = Math.floor(Math.min(0.03 * rate, y.length / 3));
  if (fade < 8) return y;
  // the end may be cut up to 17 ms earlier (one period of 60 Hz), so that the periods line up
  const reach = Math.floor(Math.min(0.017 * rate, y.length / 6));
  let [best, cut] = [-Infinity, 0];
  for (let d = 0; d <= reach; d++) {
    const from = y.length - d - fade;
    let [xy, yy, xx] = [0, 1e-12, 1e-12];
    for (let i = 0; i < fade; i += 2) {
      const [a, b] = [y[i], y[from + i]];
      xy += a * b;
      yy += b * b;
      xx += a * a;
    }
    const c = xy / Math.sqrt(xx * yy);
    if (c > best) [best, cut] = [c, d];
  }
  const from = y.length - cut - fade;
  const out = y.slice(0, from);
  // the weights keep the level, whether the two waves agree (sum 1) or not (sum of squares 1)
  const r = Math.max(0, best);
  for (let i = 0; i < fade; i++) {
    const w = (i + 0.5) / fade;
    const k = 1 / Math.sqrt(w * w + (1 - w) * (1 - w) + 2 * r * w * (1 - w));
    out[i] = k * (w * y[i] + (1 - w) * y[from + i]);
  }
  return out;
}
