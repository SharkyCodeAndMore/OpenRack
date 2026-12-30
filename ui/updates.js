/* Updates of the games. The launcher does the work; this only shows what it writes down. */
let updates = {}, nextLook = 0, watching = null;

const updateOf = g => updates[g.id];
const size = b => b >= 1e9 ? `${(b / 1e9).toLocaleString(root.lang, { maximumFractionDigits: 1 })} GB` : `${Math.max(1, Math.round(b / 1e6)).toLocaleString(root.lang)} MB`;
/** 0 to 100, or null while the launcher has not said how much there is. */
const percent = u => u.total && u.done ? Math.min(100, Math.floor(u.done / u.total * 100)) : null;

/** Looks now, and again later: often only while something is downloading. Asks nothing while the window is out of sight. */
async function lookForUpdates() {
  clearTimeout(nextLook);
  try {
    if (!tucked && !await win.isMinimized().catch(() => false)) {
      const now = await invoke("updates") || {};
      if (JSON.stringify(now) !== JSON.stringify(updates)) { updates = now; paintUpdates(); }
      lookAtAwards();
    }
    finishWatching();
  } catch (e) { console.error(e); }
  clearTimeout(nextLook);
  nextLook = setTimeout(lookForUpdates, watching || Object.values(updates).some(u => u.state === "running") ? 1500 : 20000);
}
/** After pressing Play on a game with an update, OpenRack stays to show it and steps aside when it ends. */
function watchUpdate(g) {
  watching = { id: g.id, since: Date.now(), ran: false };
  lookForUpdates();
}
function finishWatching() {
  if (!watching) return;
  const u = updates[watching.id];
  if (u?.state === "running") { watching.ran = true; return; }
  if (!u) { watching = null; stepAside(); }
  // It never started, or it was paused in Steam: nothing to wait for.
  else if (watching.ran ? u.state === "paused" : Date.now() - watching.since > 90000) watching = null;
}

function updateText(u) {
  if (u.state === "pending") return T.updateReady;
  const p = percent(u), left = u.total ? ` · ${T.remaining(size(u.total - u.done))}` : "";
  return (u.state === "paused" ? T.updatePaused : T.updatingGame) + (p === null ? "" : ` ${p} %`) + left;
}
/** Changes only what is about updates, so nothing else on the page moves. */
function paintUpdates() {
  for (const item of document.querySelectorAll("#wall .item")) {
    const u = updates[item.dataset.id];
    let e = item.querySelector(".fresh");
    if (!u) { e?.remove(); continue; }
    if (!e) {
      e = document.createElement("div");
      e.className = "fresh";
      e.innerHTML = `${icon("download")}<i></i>`;
      item.querySelector(".case").append(e);
    }
    paintBar(e, u);
    e.title = updateText(u);
  }
  const g = current && find(current), row = $("#detail .update"), play = $("#detail .btn.play");
  if (!g || !row) return;
  const u = updateOf(g), steam = g.source === "steam";
  row.hidden = !u;
  const label = !u ? T.play : u.state === "running" ? T.updatingGame : steam ? T.updateAndPlay : T.update;
  if (play.dataset.label !== label) { play.dataset.label = label; play.innerHTML = icon(u ? "download" : "play") + label; }
  play.disabled = u?.state === "running";
  if (!u) return;
  row.querySelector("span").textContent = updateText(u);
  row.querySelector("button").hidden = !steam;
  paintBar(row, u);
}
function paintBar(e, u) {
  const p = percent(u);
  e.dataset.state = u.state;
  e.classList.toggle("unknown", u.state === "running" && p === null);
  e.style.setProperty("--done", (p ?? 0) + "%");
}
