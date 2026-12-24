/** Turns a theme (docs/themes.md) into the variables of app.css. Also used by scripts/themes.mjs. */
function themeVars(t) {
  const c = t.colors, s = t.apps?.openrack || {};
  const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
  const mix = (a, b, n) => "#" + rgb(a).map((v, i) => Math.round(v + (rgb(b)[i] - v) * n).toString(16).padStart(2, "0")).join("");
  const f = s.coverFilter;
  return {
    "color-scheme": t.scheme,
    "--wall": c.background, "--wall-2": c.surface, "--ink": c.text, "--dim": c.muted, "--line": c.line,
    "--panel": c.raised, "--hover": c.hover, "--accent": c.accent, "--on-accent": c.onAccent,
    "--top": s.top || mix(c.raised, c.text, .24), "--front": s.front || mix(c.raised, c.text, .1), "--front-ink": s.frontInk || c.text, "--edge": s.edge || mix(c.raised, c.text, .45),
    "--under": s.glow ? `linear-gradient(${s.glow}, ${s.glow.slice(0, 7)}00)` : "none",
    "--case": (s.caseRadius ?? 4) + "px", "--spine": s.spine || mix(c.background, "#000000", .35), "--drop": s.shadow || "#00000080",
    ...f && { "--tint": `grayscale(${f.grayscale ?? 0}) contrast(${f.contrast ?? 1}) sepia(${f.sepia ?? 0}) hue-rotate(${f.hueRotate ?? 0}deg) saturate(${f.saturate ?? 1}) brightness(${f.brightness ?? 1})` },
  };
}
/** The attribute works on any element, which is how the theme picker draws its samples. */
const themeCss = t => `[data-theme="${t.id}"] { ${Object.entries(themeVars(t)).map(([k, v]) => `${k}: ${v};`).join(" ")} }`;
if (typeof module !== "undefined") module.exports = { themeCss };
