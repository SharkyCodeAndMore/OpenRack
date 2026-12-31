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
      if (JSON.stringify(now) !== JSON.stringify(updates)) {
        const ids = u => Object.keys(u).sort().join(), other = ids(now) !== ids(updates);
        updates = now;
        if (other && !current) reshelve(); else paintUpdates();
      }
      lookAtAwards();
    }
    finishWatching();
  } catch (e) { console.error(e); }
  clearTimeout(nextLook);
  nextLook = setTimeout(lookForUpdates, watching || Object.values(updates).some(u => u.state === "running") ? 1500 : 20000);
}
/** The shelf of updates changed: draws again without moving what the person is looking at, nor the keyboard. */
function reshelve() {
  const main = $("#main"), height = main.scrollHeight, top = main.scrollTop;
  const on = document.activeElement?.closest?.(".item"), row = on?.closest(".row").dataset.key;
  render();
  if (top) main.scrollTop = top + main.scrollHeight - height;
  if (on) (document.querySelector(`.row[data-key="${CSS.escape(row || "")}"] .item[data-id="${CSS.escape(on.dataset.id)}"] .case`) || document.querySelector(`.item[data-id="${CSS.escape(on.dataset.id)}"] .case`))?.focus({ preventScroll: true, focusVisible: false });
}
/** After pressing Play on a game with an update, OpenRack stays to show it and steps aside when it ends. */
function watchUpdate(g, only = false) {
  watching = { id: g.id, since: Date.now(), ran: false, only };
  lookForUpdates();
}
/** Updates a game without opening it. */
async function onlyUpdate(g) {
  try {
    await invoke("update_game", { id: g.id, close: cfg.closeSteam });
    toast(T.updateAsked(g.name));
    watchUpdate(g, true);
    paintUpdates();
  } catch (e) { console.error(e); toast(T.updateNotStarted(g.name)); }
}
function finishWatching() {
  if (!watching) return;
  const u = updates[watching.id];
  if (u?.state === "running") { watching.ran = true; return; }
  if (!u) {
    const { id, only } = watching;
    watching = null;
    if (only) toast(T.updated(find(id)?.name || "")); else stepAside();
  }
  // Steam checks the whole game before updating only, and writes nothing down meanwhile: minutes in a big one.
  // It never started, or it was paused in Steam: nothing to wait for.
  else if (watching.ran ? u.state === "paused" : Date.now() - watching.since > (watching.only ? 900000 : 90000)) {
    const { id, only, ran } = watching;
    watching = null;
    if (only && !ran) toast(T.updateNotStarted(find(id)?.name || ""));
    paintUpdates();
  }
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
  const asked = u.state === "pending" && watching?.only && watching.id === g.id;
  row.querySelector("span").textContent = asked ? T.checkingGame : updateText(u);
  // Before it starts, the button updates without playing. Then it leads to Steam, to pause or cancel.
  const only = u.state === "pending" && onWindows, b = row.querySelector("button"), says = only ? T.onlyUpdate : T.downloads;
  b.hidden = !steam;
  b.dataset.act = only ? "onlyUpdate" : "downloads";
  b.disabled = asked;
  if (b.textContent !== says) b.textContent = says;
  paintBar(row, u);
}
function paintBar(e, u) {
  const p = percent(u);
  e.dataset.state = u.state;
  e.classList.toggle("unknown", u.state === "running" && p === null);
  e.style.setProperty("--done", (p ?? 0) + "%");
}
