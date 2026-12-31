"use strict";
const { core, window: tw, dialog } = window.__TAURI__;
const invoke = core.invoke, win = tw.getCurrentWindow();
const $ = s => document.querySelector(s);
const root = document.documentElement;

const THEMES = ["vitrina", "nogal", "papel", "arcade", "cenote", "cartucho"];
const SOURCES = ["steam", "epic", "xbox", "riot", "battlenet", "ea", "ubisoft", "gog", "rockstar", "heroic", "lutris", "other", "manual"];
const NAMES = { steam: "Steam", epic: "Epic Games", xbox: "Xbox", riot: "Riot Games", battlenet: "Battle.net", ea: "EA", ubisoft: "Ubisoft", gog: "GOG", rockstar: "Rockstar", heroic: "Heroic", lutris: "Lutris" };

// Themes added by the person, and the one shared by the three apps, if any.
let installed = [], shared = null, mine = {}, keeping = 0;
let cfg = { theme: "vitrina", lang: "", sort: "launcher", size: 158, after: "hide", motion: true, online: true, updates: true, favorites: [], hidden: [], shown: [], shelves: {}, order: {}, played: {}, direct: {}, directFirst: false, closeSteam: true, tray: true, startHidden: true, manual: [] };
// Hidden games are shown only until they are hidden again or OpenRack closes, so this is not saved.
let showHidden = false, locked = false;
// The window is closed and OpenRack waits next to the clock.
let tucked = false;
// Whether Windows opens OpenRack when it starts. Windows keeps it, so it is asked there.
let startup = false;
const onWindows = navigator.userAgent.includes("Windows");
let version = "";
let games = [], launchers = [], tab = "all", current = null, T = TEXT.es, lastScan = 0, scanning = null;

/* Small helpers */
const icon = n => `<svg class="i" viewBox="0 -960 960 960" aria-hidden="true"><path d="${ICONS[n]}"/></svg>`;
const esc = s => String(s).replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);
const src = p => esc(core.convertFileSrc(p));
const plain = s => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
const sourceName = s => NAMES[s] || T[s];
const byName = (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true });
const lastOf = g => Math.max(g.lastPlayed || 0, cfg.played[g.id] || 0);
const byLast = (a, b) => lastOf(b) - lastOf(a) || byName(a, b);
const has = (list, id) => list.includes(id);
const toggle = (list, id) => { const i = list.indexOf(id); i < 0 ? list.push(id) : list.splice(i, 1); };
/** Hidden here, or in Steam unless it was brought back here. */
const isHidden = g => has(cfg.hidden, g.id) || (g.hidden && !has(cfg.shown, g.id));
const find = id => games.find(g => g.id === id);

let saving;
function save() {
  clearTimeout(saving);
  saving = setTimeout(flush, 250);
}
function flush() {
  clearTimeout(saving); saving = 0;
  putTray();
  return invoke("save_config", { config: cfg }).catch(console.error);
}
let toastTimer;
function toast(t) {
  const e = $("#toast");
  e.textContent = t; e.classList.add("show");
  clearTimeout(toastTimer); toastTimer = setTimeout(() => e.classList.remove("show"), 2800);
}
/** Runs a change with a view transition where the engine has them. */
function transition(change) {
  if (!cfg.motion || !document.startViewTransition) { change(); return Promise.resolve(); }
  const t = document.startViewTransition(change);
  // Another one can start before this one is ready.
  t.ready.catch(() => {});
  return t.finished.catch(() => {});
}

/** The new theme opens as a circle from a point. */
let opening = 0;
async function openTheme(x, y, change) {
  const mine = ++opening;
  root.style.setProperty("--cx", x + "px");
  root.style.setProperty("--cy", y + "px");
  root.classList.add("theming");
  await transition(change);
  if (mine === opening) root.classList.remove("theming");
}
const middle = e => { const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };

/* Look */
const known = id => has(THEMES, id) || installed.some(t => t.id === id);
/** While the apps share a theme, that one wins; the one chosen here is kept for later. */
const themeNow = () => known(shared) ? shared : known(cfg.theme) ? cfg.theme : "vitrina";
async function loadThemes() {
  const r = await invoke("themes").catch(e => console.error(e));
  installed = r?.installed || []; shared = r?.active || null;
  if (!keeping) mine = r?.mine || {}; // what is being changed here is newer
  $("#installed").textContent = installed.map(themeCss).join("\n");
}
/* Pictures behind the shelf: the person's own, or the ones of the theme */
const drawn = {};
/** Draws what the theme and the person ask for. A picture is only read again when it is another one. */
async function paintScene() {
  const id = themeNow(), t = installed.find(t => t.id === id);
  await Promise.all(["background", "character"].map(async slot => {
    const own = mine[slot], conf = own || t?.images?.[slot], e = $("#" + slot);
    const key = conf ? (own ? "" : JSON.stringify(t)) + conf.file : "";
    if (drawn[slot] !== key) {
      drawn[slot] = key;
      let url = "";
      if (conf) try {
        const bytes = await invoke("picture", { theme: own ? null : id, slot });
        if (drawn[slot] !== key) return;
        url = URL.createObjectURL(new Blob([bytes]));
        e.src = url; await e.decode();
      } catch (x) { console.error(x); URL.revokeObjectURL(url); url = ""; }
      if (drawn[slot] !== key) return URL.revokeObjectURL(url);
      if (e.dataset.url) URL.revokeObjectURL(e.dataset.url);
      e.dataset.url = url; e.hidden = !url;
      if (!url) e.removeAttribute("src");
    }
    if (conf) Object.assign(e.dataset, { side: conf.side || "right", size: conf.size ?? .8 });
    if (slot === "background") {
      e.style.setProperty("--blur", conf?.blur ?? 0);
      root.classList.toggle("pictured", !!conf && !e.hidden);
      $("#scene").style.setProperty("--dimmed", conf && !e.hidden ? conf.dim ?? .6 : 0);
    } else e.style.opacity = conf?.opacity ?? 1;
  }));
  placeCharacter();
}
/** Its height comes from the size, and the shelf leaves it that width. In a narrow window it is not shown. */
function placeCharacter() {
  const e = $("#character"), there = !!e.dataset.url && innerWidth >= 860;
  e.hidden = !there;
  let room = 0;
  if (there) {
    let h = (innerHeight - 52) * e.dataset.size, w = h * e.naturalWidth / e.naturalHeight;
    const most = innerWidth * .34;
    if (w > most) { h *= most / w; w = most; }
    e.style.width = w + "px"; e.style.height = h + "px";
    e.style.left = e.dataset.side === "left" ? "0" : "auto"; e.style.right = e.dataset.side === "left" ? "auto" : "14px";
    room = Math.round(w);
  }
  root.style.setProperty("--room-l", (e.dataset.side === "left" ? room : 0) + "px");
  root.style.setProperty("--room-r", (e.dataset.side === "left" ? 0 : room) + "px");
}
/** Saves the person's pictures. Sliders call it many times, so those wait a little. */
function keepMine(wait) {
  clearTimeout(keeping);
  keeping = setTimeout(keepNow, wait);
}
async function keepNow() {
  clearTimeout(keeping);
  const now = keeping = -1 - performance.now();
  try { await invoke("set_mine", { images: mine }); } catch (e) { console.error(e); toast(T.pictureFailed); }
  if (keeping === now) keeping = 0;
}
/** Large pictures would make OpenRack slow. Gives a smaller one, or null when it already is small, unless one is `always` wanted. */
async function smaller(path, most, always) {
  const all = await createImageBitmap(new Blob([await invoke("pick_picture", { path })])), k = Math.min(1, most / Math.max(all.width, all.height));
  try {
    if (k === 1 && !always) return null;
    const c = new OffscreenCanvas(Math.max(1, Math.round(all.width * k)), Math.max(1, Math.round(all.height * k))), d = c.getContext("2d");
    d.imageSmoothingQuality = "high"; d.drawImage(all, 0, 0, c.width, c.height);
    return new Uint8Array(await (await c.convertToBlob({ type: "image/webp", quality: .9 })).arrayBuffer());
  } finally { all.close(); }
}
async function choosePicture(slot) {
  const path = await dialog.open({ filters: [{ name: T.pictures, extensions: ["png", "jpg", "jpeg", "webp"] }] });
  if (!path) return;
  try {
    const small = await smaller(path, slot === "background" ? 2560 : 1600, true);
    const file = await invoke("save_picture", small, { headers: { slot } });
    mine = { ...mine, [slot]: { ...(slot === "background" ? { dim: .6, blur: 0 } : { side: "right", size: .8, opacity: 1 }), ...mine[slot], file } };
  } catch (e) { console.error(e); return toast(T.badCover); }
  // Saved first: the picture is read from what is saved.
  await keepNow(); await paintScene(); repaintThemes();
}
function dropPicture(slot) {
  mine = { ...mine }; delete mine[slot];
  keepNow(); paintScene(); repaintThemes();
}
function repaintThemes() {
  const p = $("#pop");
  if (p.hidden || p.className !== "themes") return;
  const y = p.scrollTop; p.innerHTML = themesHtml(); p.scrollTop = y;
}
/** Another app, or the person, changed the shared folder. */
let away = false;
async function themesChanged() {
  await loadThemes();
  // Minimized: the change waits, to be seen when the window is back. No event of the page tells it reliably.
  if (away) return;
  away = true;
  const small = async () => tucked || await win.isMinimized().catch(() => false), pause = ms => new Promise(r => setTimeout(r, ms));
  if (await small()) {
    do await pause(400); while (await small());
    await pause(200);
  }
  away = false;
  if (root.dataset.theme !== themeNow()) await openTheme(...middle($("#bTheme")), () => { root.dataset.theme = themeNow(); });
  await paintScene();
  // Not while a slider is being dragged.
  if (!document.activeElement?.matches("#pop input[type=range]")) repaintThemes();
}
function applyLook() {
  const system = matchMedia("(prefers-reduced-motion: reduce)").matches;
  root.dataset.theme = themeNow();
  root.classList.toggle("still", !cfg.motion || system);
  root.style.setProperty("--w", cfg.size + "px");
  const lang = cfg.lang || (["es", "fr"].find(l => navigator.language.startsWith(l)) || "en");
  T = TEXT[lang]; root.lang = lang;
  document.querySelectorAll("[data-t]").forEach(b => { b.title = T[b.dataset.t]; b.setAttribute("aria-label", b.title); });
  $("#q").placeholder = T.search; $("#q").setAttribute("aria-label", T.search);
}
async function setTheme(name, e, x, y) {
  if (name === themeNow()) return;
  // Measured now: the button may be drawn again while saving.
  const at = x || y ? [x, y] : middle(e);
  if (shared) {
    try { await invoke("share_theme", { id: name }); } catch (e) { console.error(e); return toast(T.themeFailed); }
    shared = name;
  } else { cfg.theme = name; save(); }
  await openTheme(...at, () => {
    root.dataset.theme = name;
    document.querySelectorAll(".world").forEach(w => w.setAttribute("aria-pressed", w.dataset.theme === name));
  });
  paintScene();
}

/* The wall */
function face(g) {
  if (g.cover) return `<img src="${src(g.cover)}" alt="" draggable="false" decoding="async">`;
  if (g.icon) return `<img class="blur" src="${src(g.icon)}" alt=""><img class="ico" src="${src(g.icon)}" alt="" draggable="false">`;
  return `<span>${esc(g.name)}</span>`;
}
const box = g => `<div class="face">${face(g)}</div><div class="side"${g.cover || g.icon ? ` style="background-image:url(&quot;${src(g.cover || g.icon)}&quot;)"` : ""}><span>${esc(g.name)}</span></div>`;

function item(g, n, dim) {
  const fav = has(cfg.favorites, g.id);
  return `<li class="item${dim && isHidden(g) ? " off" : ""}" data-id="${esc(g.id)}" style="--n:${Math.min(n, 40)}">
    <button class="case" aria-label="${esc(g.name)}">${box(g)}</button>
    <button class="go" tabindex="-1" aria-label="${esc(T.play + " " + g.name)}">${icon("play")}</button>
    <div class="tag">${fav ? icon("star_on") : ""}<span>${esc(g.name)}</span></div></li>`;
}

/** Each one is [title, games, key]. Only the ones with a key can be arranged by hand. */
function sections() {
  const q = plain($("#q").value.trim());
  const seen = games.filter(g => showHidden || !isHidden(g));
  if (q) return [[null, seen.filter(g => plain(g.name).includes(q) || plain(sourceName(g.source)).includes(q)).sort(byName)]];
  // Hidden games, while they are shown, stand on a shelf of their own and on no other.
  const here = tab === "all" ? seen : seen.filter(g => g.source === tab);
  const secret = arrange("hidden", here.filter(isHidden)), pool = here.filter(g => !isHidden(g));
  // First what needs an update, whatever the order. These games are also in their own places.
  const late = pool.filter(updateOf).sort(byName);
  const out = [[T.hiddenGames, secret, "hidden"], [T.toUpdate, late]];
  const rest = secret.length || late.length ? tab === "all" ? T.all : sourceName(tab) : null;
  if (cfg.sort === "az") return [...out, [rest, pool.sort(byName)]];
  if (cfg.sort === "recent") return [...out, [rest, pool.sort(byLast)]];
  if (tab !== "all") return [...out, [sourceName(tab), arrange(tab, pool, byLast), tab]];

  const lately = Date.now() / 1000 - 30 * 86400;
  out.push([T.playedLately, pool.filter(g => lastOf(g) > lately).sort(byLast).slice(0, columns())]);
  const placed = new Set();
  const shelf = (title, key, list) => { list.forEach(g => placed.add(g.id)); out.push([title, arrange(key, list), key]); };
  shelf(T.favorites, "favorites", pool.filter(g => has(cfg.favorites, g.id)));
  for (const [name, ids] of Object.entries(cfg.shelves)) shelf(name, "shelf:" + name, pool.filter(g => has(ids, g.id)));
  for (const s of SOURCES) out.push([sourceName(s), arrange(s, pool.filter(g => g.source === s && !placed.has(g.id))), s]);
  return out;
}
const columns = () => Math.max(1, Math.floor(($("#wall").clientWidth + 34) / (cfg.size + 34)));

function render(enter) {
  if (drag) { drag.late = true; return; }
  const seen = games.filter(g => showHidden || !isHidden(g));
  const present = SOURCES.filter(s => seen.some(g => g.source === s));
  if (tab !== "all" && !present.includes(tab)) tab = "all";
  const count = s => s === "all" ? seen.length : seen.filter(g => g.source === s).length;
  $("#tabs").innerHTML = ["all", ...present].map(s => `<button data-tab="${s}" aria-pressed="${s === tab}">${s === "all" ? T.all : sourceName(s)}<small>${count(s)}</small></button>`).join("");
  $("#sort").innerHTML = [["launcher", T.byLauncher], ["az", T.az], ["recent", T.recent]].map(([k, t]) => `<button data-sort="${k}" aria-pressed="${k === cfg.sort}">${t}</button>`).join("");

  const wall = $("#wall"), q = $("#q").value.trim();
  const list = sections().filter(s => s[1].length);
  let n = 0;
  wall.className = enter ? "enter" : "";
  wall.innerHTML = list.map(([title, gs, key]) => `<section class="shelf">${title ? `<h2>${esc(title)}<small>${T.count(gs.length)}</small>${has(launchers, key) ? `<button class="visit" data-launcher="${key}" title="${esc(T.visit(sourceName(key)))}">${T.goLauncher}</button>` : ""}</h2>` : ""}<ul class="row"${key ? ` data-key="${esc(key)}"` : ""}>${gs.map(g => item(g, n++, q)).join("")}</ul></section>`).join("");
  if (!list.length && lastScan) {
    wall.innerHTML = q
      ? `<div class="empty"><b>${esc(T.noMatch(q))}</b>${T.noMatchTip}<button class="btn" data-do="clear">${T.clear}</button></div>`
      : `<div class="empty"><b>${T.empty}</b>${T.emptyTip}<button class="btn" data-do="add">${icon("add")}${T.addGame}</button></div>`;
  }
  glow();
  paintUpdates();
}
/** The light or shadow below each board: one strip per row. */
function glow() {
  document.querySelectorAll("#wall .glow").forEach(g => g.remove());
  // All measured first: drawing in between would make the page place everything again for each shelf.
  const rows = [...document.querySelectorAll("#wall .row")].map(row => [row, new Set([...row.children].map(c => c.offsetTop))]);
  for (const [row, tops] of rows) {
    for (const y of tops) {
      const g = document.createElement("li");
      g.className = "glow"; g.ariaHidden = "true";
      g.style.top = `calc(${y}px + var(--y) + var(--top-h) + var(--front-h))`;
      row.append(g);
    }
  }
}

/* Finding games */
function scan(loud) {
  if (scanning) return scanning;
  return scanning = (async () => {
    try {
      const [found, there, now] = await Promise.all([invoke("games", { labels: [T.coverFile, T.wideFile] }), invoke("launchers").catch(() => null), invoke("updates").catch(() => null)]);
      // Known before the first drawing, so the shelves do not move afterwards.
      if (!lastScan) updates = now || {};
      const first = !lastScan, changed = JSON.stringify([found, there || []]) !== JSON.stringify([games, launchers]);
      games = found; launchers = there || []; lastScan = Date.now();
      putTray();
      if (first || changed) render(first);
      if (loud) toast(T.scanned(games.length));
      covers();
      lookForUpdates();
    } catch (e) { console.error(e); toast(T.scanFailed); lastScan ||= Date.now(); }
    finally { scanning = null; }
  })();
}
let fetching = false;
async function covers() {
  if (!cfg.online || fetching) return;
  fetching = true;
  const queue = games.filter(g => !g.cover || !g.hero);
  const work = async () => {
    for (let g; (g = queue.shift());) {
      const n = await invoke("find_art", { id: g.id }).catch(() => null);
      const i = games.findIndex(x => x.id === g.id);
      if (!n || i < 0) continue;
      games[i] = n;
      if (n.cover !== g.cover) document.querySelectorAll(`.item[data-id="${CSS.escape(g.id)}"] .case`).forEach(c => c.innerHTML = box(n));
      paintUpdates();
    }
  };
  await Promise.all([work(), work(), work()]);
  fetching = false;
}

/* Actions */
async function play(g) {
  // Chosen in the icon with the window away: it stays away, unless there is something to tell.
  const quiet = tucked;
  try {
    // Waiting for the answer can take some seconds; the message and minimizing do not wait.
    const opening = invoke("launch", { id: g.id, direct: cfg.directFirst && cfg.direct[g.id] !== false, close: cfg.closeSteam, back: afterOpening() === "hide" && !quiet });
    // Steam updates a game before opening it: OpenRack waits to show that.
    const first = g.source === "steam" && updateOf(g);
    const aside = ["hide", "minimize"].includes(cfg.after) && !first && !quiet;
    if (first && quiet) invoke("come_back");
    toast(first ? T.updatingFirst(g.name) : T.opening(g.name));
    const early = aside && setTimeout(stepAside, 700);
    let alone;
    try { alone = await opening; } catch (e) { clearTimeout(early); throw e; }
    if (alone !== null) cfg.direct[g.id] = alone;
    cfg.played[g.id] = Math.floor(Date.now() / 1000);
    await flush();
    if (first) watchUpdate(g);
    else if (cfg.after === "close") setTimeout(() => invoke("quit"), 700);
    setTimeout(() => current ? openDetail(current, true) : render(), 1200);
  } catch (e) { console.error(e); if (quiet) invoke("come_back"); toast(T.failed(g.name)); }
}
/** The game chosen in the menu of the icon, if any. */
async function playAsked() {
  const id = await invoke("asked").catch(() => null);
  if (!id) return;
  await scanning;
  const g = find(id);
  if (g) await play(g); else { invoke("come_back"); toast(T.gone); }
  invoke("rest");
}
/** Only Windows has the icon to hide in. */
const afterOpening = () => cfg.after === "hide" && !onWindows ? "minimize" : cfg.after;
/** What Settings says to do with the window once a game opens. */
async function stepAside() {
  const what = afterOpening();
  if (what === "hide") invoke("step_aside");
  if (what === "minimize") win.minimize();
  if (what === "close") { if (saving) await flush(); invoke("quit"); }
}
async function changePicture(g, background, reset) {
  let path = null;
  if (!reset) {
    path = await dialog.open({ filters: [{ name: T.pictures, extensions: ["png", "jpg", "jpeg", "webp", "gif", "avif"] }] });
    if (!path) return;
  }
  try {
    // The other kinds can move, and stay as they are.
    if (/\.(png|jpe?g|webp)$/i.test(path || "")) {
      const small = await smaller(path, background ? 2560 : 1200).catch(() => null);
      if (small) path = await invoke("keep_smaller", small);
    }
    await invoke("set_cover", { id: g.id, background, path, label: background ? T.wideFile : T.coverFile }); } catch (e) { console.error(e); return toast(T.badCover); }
  await rescan();
}
async function rescan() {
  await scanning; await scan();
  if (current) openDetail(current, true);
}
async function addGame() {
  closePop();
  const path = await dialog.open({ filters: [{ name: T.programs, extensions: ["exe", "lnk", "url", "bat", "AppImage", "sh", "x86_64"] }] });
  if (!path || cfg.manual.some(m => m.path === path)) return;
  cfg.manual.push({ name: path.split(/[\\/]/).pop().replace(/\.[^.]+$/, ""), path });
  await flush(); await rescan();
}
async function removeManual(g) {
  cfg.manual = cfg.manual.filter(m => "manual:" + m.path !== g.id);
  await flush(); if (current) await closeDetail(); await rescan();
}
function setFavorite(g) { toggle(cfg.favorites, g.id); save(); current ? openDetail(current, true) : render(); }
function setDirect(g) {
  // Without an entry the next launch tries again; false always uses the launcher.
  if (cfg.direct[g.id] === false) delete cfg.direct[g.id]; else cfg.direct[g.id] = false;
  save(); openDetail(current, true);
}
function setHidden(g) {
  const hide = !isHidden(g);
  cfg.hidden = cfg.hidden.filter(i => i !== g.id); cfg.shown = cfg.shown.filter(i => i !== g.id);
  if (hide && !g.hidden) cfg.hidden.push(g.id);
  if (!hide && g.hidden) cfg.shown.push(g.id);
  save();
  if (hide) toast(T.hiddenNow(g.name));
  if (current) closeDetail(); else render();
}
const openFolder = g => invoke("open_folder", { id: g.id }).catch(() => toast(T.noFolder));

/* One game */
function when(t) {
  const day = d => new Date(d.getFullYear(), d.getMonth(), d.getDate());
  const d = new Date(t * 1000), n = Math.round((day(new Date()) - day(d)) / 864e5);
  return n <= 0 ? T.today : n === 1 ? T.yesterday : n < 30 ? T.days(n) : d.toLocaleDateString(root.lang, { day: "numeric", month: "long", year: "numeric" });
}
const canDirect = g => ["steam", "epic"].includes(g.source) && navigator.userAgent.includes("Windows");
function facts(g) {
  const f = [[T.from, sourceName(g.source)]], m = g.playtime, last = lastOf(g);
  if (m) f.push([T.time, m < 60 ? `${m} ${T.min}` : `${Math.round(m / 60).toLocaleString(root.lang)} ${T.h}`]);
  if (last) f.push([T.last, when(last)]);
  if (g.size) f.push([T.size, `${(g.size / 1e9).toLocaleString(root.lang, { maximumFractionDigits: g.size < 1e10 ? 1 : 0 })} GB`]);
  if (canDirect(g) && cfg.directFirst && g.id in cfg.direct) f.push([T.opens, cfg.direct[g.id] ? T.alone : T.withLauncher(sourceName(g.source))]);
  return f.map(([k, v]) => `<span>${k} <b>${esc(v)}</b></span>`).join("");
}
function awards(g) {
  if (!g.achievements) return "";
  const [n, all] = g.achievements;
  return `<div class="awards${n === all ? " all" : ""}" style="--done:${n / all * 100}%">${icon("trophy")}<span>${T.awards(n, all)}</span><i></i></div>`;
}
/** Steam writes them down when a game ends, so the open page asks again. */
async function lookAtAwards() {
  const g = current && find(current);
  if (g?.source !== "steam") return;
  const now = await invoke("achievements", { id: g.id }).catch(() => null);
  if (!now || String(now) === String(g.achievements)) return;
  g.achievements = now;
  if (current !== g.id) return;
  $("#detail .awards")?.remove();
  $("#detail .facts").insertAdjacentHTML("afterend", awards(g));
}
function detailHtml(g) {
  const fav = has(cfg.favorites, g.id), hid = isHidden(g), art = g.hero || g.cover || g.icon;
  const b = (act, ic, t, pressed) => `<button class="btn sq" data-act="${act}" title="${t}" aria-label="${t}"${pressed === undefined ? "" : ` aria-pressed="${pressed}"`}>${icon(ic)}</button>`;
  return `<div id="hero">${art ? `<img class="${g.hero ? "" : "soft wait"}" src="${src(art)}" alt="">` : ""}</div>
    <button id="back" class="btn" data-act="back">${icon("arrow_back")}${T.back}</button>
    ${beside(-1) ? stepButton(-1) + stepButton(1) : ""}
    <div class="sheet"><div class="big"><div class="case">${box(g)}</div></div>
    <div class="info"><h1 id="dName">${esc(g.name)}</h1><div class="facts">${facts(g)}</div>${awards(g)}
      <div class="update" hidden><span></span><i></i><button class="btn sm" data-act="downloads">${T.downloads}</button></div>
      <div class="acts"><button class="btn play" data-act="play">${icon("play")}${T.play}</button>
        ${b("fav", fav ? "star_on" : "star", fav ? T.unfavorite : T.favorite, fav)}${g.dir ? b("folder", "folder_open", T.folder) : ""}
        ${b("pictures", "image", T.changePictures)}
        ${canDirect(g) && cfg.directFirst ? b("direct", "bolt", cfg.direct[g.id] === false ? T.tryAlone : T.useLauncher(sourceName(g.source)), cfg.direct[g.id] !== false) : ""}
        ${b("hide", hid ? "visibility" : "visibility_off", hid ? T.show : T.hide)}${g.source === "manual" ? b("remove", "close", T.remove) : ""}</div>
      <div class="own"><span>${T.shelves}</span>${Object.entries(cfg.shelves).map(([n, ids]) => `<button data-shelf="${esc(n)}" aria-pressed="${has(ids, g.id)}">${esc(n)}</button>`).join("")}
        <input id="newShelf" maxlength="30" placeholder="${T.newShelf}" aria-label="${T.newShelf}"></div>
    </div></div>`;
}
let fromCase = null;
/** The case next to the open one, as they stand on the shelves, going around at the ends. */
function beside(by) {
  const all = [...document.querySelectorAll("#wall .item")];
  // The shelves may have been drawn again behind the page.
  let i = all.indexOf(fromCase);
  if (i < 0) i = all.findIndex(c => c.dataset.id === current);
  for (let n = 1; n < all.length; n++) {
    const c = all[(i + by * n + all.length * n) % all.length];
    if (c.dataset.id !== current) return c;
  }
  return null;
}
function stepButton(by) {
  const t = `${by < 0 ? T.previous : T.next}: ${esc(find(beside(by).dataset.id).name)}`;
  return `<button class="step ${by < 0 ? "left" : "right"}" data-act="${by < 0 ? "previous" : "next"}" title="${t}" aria-label="${t}">${icon(by < 0 ? "chevron_left" : "chevron_right")}</button>`;
}
let stepping = 0;
/** From one game to the next without going back to the shelves. */
async function step(by) {
  const to = beside(by), d = $("#detail");
  if (!to) return;
  closePop();
  const button = document.activeElement?.dataset?.act, mine = ++stepping;
  root.dataset.step = by < 0 ? "left" : "right";
  // Now, not when the picture changes, so that pressing fast does not lose steps.
  fromCase = to; current = to.dataset.id;
  await transition(() => {
    if (!current) return;
    d.innerHTML = detailHtml(find(current)); d.scrollTop = 0;
    paintUpdates();
    // The keyboard stays on the arrow that was pressed.
    (["previous", "next"].includes(button) ? d.querySelector(`[data-act=${button}]`) : d.querySelector(".play")).focus({ focusVisible: false });
  });
  if (mine === stepping) delete root.dataset.step;
}
function openDetail(id, quiet) {
  const g = find(id), d = $("#detail");
  if (!g) return closeDetail();
  if (quiet) { d.innerHTML = detailHtml(g); d.querySelector("#hero img")?.style.setProperty("animation", "none"); paintUpdates(); return; }
  closePop();
  current = id;
  const small = fromCase = document.activeElement?.closest?.(".item") || document.querySelector(`.item[data-id="${CSS.escape(id)}"]`);
  const face = small?.querySelector(".face");
  if (face) face.style.viewTransitionName = "case";
  return transition(() => {
    if (face) face.style.viewTransitionName = "";
    d.innerHTML = detailHtml(g); d.hidden = false; d.scrollTop = 0;
    paintUpdates(); lookAtAwards();
    $("#main").inert = true;
    d.querySelector(".big .face").style.viewTransitionName = "case";
    d.querySelector(".play").focus({ focusVisible: false });
  }).then(() => d.querySelector(".big .face")?.style.removeProperty("view-transition-name"));
}
function closeDetail() {
  if (!current) return Promise.resolve();
  const id = current, d = $("#detail"), top = $("#main").scrollTop;
  current = null;
  const face = d.querySelector(".big .face");
  if (face) face.style.viewTransitionName = "case";
  let back;
  return transition(() => {
    const wasIn = fromCase ? [...document.querySelectorAll(`.item[data-id="${CSS.escape(id)}"]`)].indexOf(fromCase) : 0;
    d.hidden = true; d.innerHTML = ""; $("#main").inert = false;
    render(); $("#main").scrollTop = top;
    const all = document.querySelectorAll(`.item[data-id="${CSS.escape(id)}"]`);
    back = all[wasIn] || all[0];
    back?.scrollIntoView({ block: "nearest" });
    back?.querySelector(".case").focus({ preventScroll: true, focusVisible: false });
    const f = back?.querySelector(".face");
    if (f) f.style.viewTransitionName = "case";
  }).then(() => back?.querySelector(".face").style.removeProperty("view-transition-name"));
}
function act(name, g) {
  ({ back: closeDetail, play: () => play(g), fav: () => setFavorite(g), folder: () => openFolder(g), pictures: () => pictures(g), previous: () => step(-1), next: () => step(1), onlyUpdate: () => onlyUpdate(g), downloads: () => invoke("open_downloads").catch(() => toast(T.failed("Steam"))), cover: () => changePicture(g, false), wide: () => changePicture(g, true), resetCover: () => changePicture(g, false, true), resetWide: () => changePicture(g, true, true), where: () => invoke("show_picture", { id: g.id }).catch(() => toast(T.noImage)), hide: () => setHidden(g), remove: () => removeManual(g), direct: () => setDirect(g), details: () => openDetail(g.id) })[name]();
}

/* Hidden games and their password */
function setShowHidden(on) {
  showHidden = on;
  closePop();
  if (!on && current && isHidden(find(current))) return closeDetail();
  if (!current) render();
}
/** A small form: fields are [name, label, autocomplete]. `done` returns an error text, or nothing when it is ready. `lost` adds the way out for a forgotten password. */
function ask(title, note, fields, action, done, lost) {
  showPop("ask", `<form><b>${title}</b>${note ? `<p>${note}</p>` : ""}${fields.map(([n, t, a]) => `<label>${t}<input type="password" name="${n}" autocomplete="${a}" maxlength="200"></label>`).join("")}<p class="bad" role="alert"></p><div class="acts"><button class="btn play sm">${action}</button><button type="button" class="btn sm">${T.cancel}</button></div>${lost ? `<button type="button" class="lost">${T.lost}</button>` : ""}</form>`, innerWidth / 2, 74);
  const p = $("#pop"), f = p.querySelector("form");
  p.style.left = (innerWidth - p.offsetWidth) / 2 + "px";
  f.querySelector("input").focus();
  f.querySelector(".acts [type=button]").onclick = closePop;
  if (lost) f.querySelector(".lost").onclick = lostPassword;
  f.onsubmit = async e => {
    e.preventDefault();
    const b = f.querySelector(".play");
    if (b.disabled) return;
    b.disabled = true;
    const bad = await done(Object.fromEntries(new FormData(f))).catch(e => (console.error(e), T.passwordFailed));
    b.disabled = false;
    if (!bad || !f.isConnected) return;
    f.querySelector(".bad").textContent = bad;
    f.classList.remove("shake"); void f.offsetWidth; f.classList.add("shake");
    f.querySelector("input").select();
  };
}
function revealHidden() {
  if (showHidden) return setShowHidden(false);
  if (!locked) return setShowHidden(true);
  ask(T.hiddenGames, "", [["password", T.passwordField, "current-password"]], T.reveal, async v => {
    if (!await invoke("check_password", { password: v.password })) return T.wrong;
    setShowHidden(true);
  }, true);
}
/** Windows Hello lets its owner set a new password. Without it, only the steps to remove it by hand. */
async function lostPassword() {
  const f = $("#pop form"), { hello, file } = await invoke("forgot_password");
  if (!f.isConnected || $("#pop").hidden) return;
  if (!hello) {
    showPop("ask", `<div class="steps"><b>${T.lost}</b><p>${T.byHand}</p><ol>${T.steps.map(s => `<li>${s}</li>`).join("")}</ol><code>${esc(file)}</code><p>${T.nothingLost}</p><div class="acts"><button class="btn sm">${T.close}</button></div></div>`, innerWidth / 2, 74);
    const p = $("#pop"), b = p.querySelector("button");
    p.style.left = (innerWidth - p.offsetWidth) / 2 + "px";
    b.onclick = closePop; b.focus();
    return;
  }
  ask(T.lost, T.helloNote, NEW_PASSWORD(), T.save, async v => {
    if (v.new !== v.again) return T.different;
    if (!v.new) return T.writeOne;
    if (!await invoke("reset_password", { new: v.new, why: T.helloWhy })) return T.helloNo;
    locked = true;
    setShowHidden(false);
    toast(T.passwordSaved);
  });
}
const NEW_PASSWORD = () => [["new", T.newPassword, "new-password"], ["again", T.again, "new-password"]];
function editPassword() {
  const fields = NEW_PASSWORD();
  if (locked) fields.unshift(["current", T.currentPassword, "current-password"]);
  ask(T.password, locked ? T.emptyRemoves : T.forget, fields, T.save, async v => {
    if (v.new !== v.again) return T.different;
    if (!v.new && !locked) return T.writeOne;
    if (!await invoke("change_password", { current: v.current || "", new: v.new })) return T.wrong;
    locked = !!v.new;
    setShowHidden(false);
    toast(locked ? T.passwordSaved : T.passwordRemoved);
  }, locked);
}
// With a password, leaving the window hides them again.
document.addEventListener("visibilitychange", () => { if (document.hidden && locked && showHidden) setShowHidden(false); });

/* The icon next to the clock */
let trayNow = "";
function putTray() {
  if (!onWindows) return;
  // Until the games are found, the menu keeps the ones it had.
  const now = { on: cfg.tray, open: T.openApp, quit: T.quit, games: games.length ? trayGames() : null }, text = JSON.stringify(now);
  if (text === trayNow) return;
  trayNow = text;
  invoke("tray", now).catch(console.error);
}
/** The first favorite on its shelf and the last four played. Hidden games are never here, not even while they are shown. */
function trayGames() {
  const seen = games.filter(g => !isHidden(g)), pair = g => [g.id, g.name];
  const first = arrange("favorites", seen.filter(g => has(cfg.favorites, g.id))).slice(0, 1);
  const last = seen.filter(g => g !== first[0] && lastOf(g)).sort(byLast).slice(0, 4);
  return [{ title: T.favorite, games: first.map(pair) }, { title: T.recent, games: last.map(pair) }].filter(s => s.games.length);
}
async function setStartup(on) {
  try { await invoke("set_startup", { on }); } catch (e) { console.error(e); toast(T.startupFailed); }
  await askStartup();
  if ($("#pop").className !== "set" || $("#pop").hidden) return;
  $("#pop").innerHTML = settingsHtml();
  $("#pop [data-startup]").focus();
}
/** It can also be changed in Windows. */
async function askStartup() { if (onWindows) startup = !!await invoke("startup").catch(() => false); }
/** The window went to the icon, or came back from it. */
async function onTucked(on) {
  tucked = on;
  if (on) {
    watching = null;
    if (showHidden) setShowHidden(false); else closePop();
    if (saving) flush();
    return;
  }
  locked = await invoke("has_password").catch(() => true);
  themesChanged();
  lookForUpdates();
  if (cfg.updates && Date.now() - lastCheck > 6 * 3600e3) checkUpdate();
}

/* New versions */
let newVersion = "", updating = false, lastCheck = 0;
/** Asks for a new version. `loud` also tells when there is none, or when it could not be asked. */
async function checkUpdate(loud) {
  if (updating) return;
  lastCheck = Date.now();
  try {
    newVersion = await invoke("check_update") || "";
    if (newVersion) updateBar(); else if (loud) toast(T.upToDate);
  } catch (e) { console.error(e); if (loud) toast(T.checkFailed); }
}
function updateBar() {
  const e = $("#update");
  e.hidden = !newVersion;
  if (!newVersion || updating) return;
  e.innerHTML = `<span>${T.newVersion(newVersion)}</span><button class="btn sm now">${T.update}</button><button class="later" title="${T.later}" aria-label="${T.later}">${icon("close")}</button>`;
  e.querySelector(".now").onclick = installUpdate;
  e.querySelector(".later").onclick = () => { e.hidden = true; };
}
async function installUpdate() {
  if (updating) return;
  updating = true;
  const e = $("#update");
  e.innerHTML = `<span>${T.downloading(0)}</span>`;
  const progress = new window.__TAURI__.core.Channel();
  progress.onmessage = n => { if (updating) e.firstChild.textContent = n < 100 ? T.downloading(n) : T.installing; };
  try {
    await flush();
    await invoke("install_update", { progress });
  } catch (x) { console.error(x); toast(T.updateFailed); }
  updating = false;
  updateBar();
}

/* Popovers */
let popFrom = null;
function closePop() {
  $("#pop").hidden = true;
  popFrom?.setAttribute("aria-expanded", "false"); popFrom = null;
}
function showPop(kind, html, x, y, from) {
  closePop();
  const p = $("#pop");
  p.className = kind; p.innerHTML = html; p.hidden = false;
  p.style.setProperty("--from", from ? "100% 0" : "0 0");
  const r = { w: p.offsetWidth, h: p.offsetHeight };
  p.style.left = Math.max(8, Math.min(from ? x - r.w : x, innerWidth - r.w - 8)) + "px";
  p.style.top = Math.max(8, Math.min(y, innerHeight - r.h - 8)) + "px";
  popFrom = from || null; from?.setAttribute("aria-expanded", "true");
}
function under(button, kind, html) {
  if (popFrom === button) return closePop();
  const r = button.getBoundingClientRect();
  showPop(kind, html, r.right, r.bottom + 6, button);
}
function themes(e) {
  under(e.currentTarget, "themes", themesHtml());
}
function themesHtml() {
  const all = [...THEMES.map(id => [id, T[id]]), ...installed.map(t => [t.id, t.name[root.lang] || t.name.en])];
  return all.map(([id, name]) => `<button class="world" data-theme="${id}" title="${esc(name)}" aria-pressed="${id === root.dataset.theme}"><div><i></i><i></i><i></i></div><span>${esc(name)}</span></button>`).join("")
    + `<div class="more">${slotHtml("background")}${slotHtml("character")}<label class="opt"><span>${T.sameTheme}<small>${T.sameThemeNote}</small></span><input type="checkbox" class="sw" data-share${shared ? " checked" : ""}></label>
      <div class="acts"><button class="btn sm" data-do="theme">${icon("add")}${T.installTheme}</button><button class="btn sm" data-do="themes">${icon("folder_open")}${T.themeFolder}</button></div></div>`;
}
/** The space for a picture, and its controls once there is one. */
function slotHtml(slot) {
  const m = mine[slot], bg = slot === "background";
  const slide = (k, t, min, max, step) => `<label class="opt"><span>${t}</span><input type="range" data-mine="${slot}.${k}" min="${min}" max="${max}" step="${step}" value="${m[k]}"></label>`;
  return `<div class="slot"><div class="opt"><span>${bg ? T.background : T.character}<small>${bg ? T.backgroundNote : T.characterNote}</small></span><span class="pair"><button class="btn sm" data-pick="${slot}">${m ? T.change : T.choose}</button>${m ? `<button class="btn sm" data-drop="${slot}">${T.takeOff}</button>` : ""}</span></div>`
    + (!m ? "" : bg ? slide("dim", T.dim, 0, 1, .05) + slide("blur", T.blur, 0, 40, 1)
      : slide("size", T.size, .3, 1, .05) + slide("opacity", T.opacity, .1, 1, .05) + `<div class="opt"><span>${T.side}</span><button class="btn sm" data-side>${m.side === "left" ? T.left : T.right}</button></div>`) + "</div>";
}
/** Turning it off gives each app its own theme back. */
async function shareTheme(on) {
  const id = on ? themeNow() : null;
  try { await invoke("share_theme", { id }); } catch (e) { console.error(e); toast(T.themeFailed); }
  await themesChanged();
}
async function installTheme() {
  const path = await dialog.open({ filters: [{ name: T.themes, extensions: ["opentheme"] }] });
  if (!path) return;
  let t;
  try { t = await invoke("install_theme", { path }); } catch (e) {
    console.error(e);
    return toast({ newer: T.newerTheme, official: T.haveTheme, io: T.themeFailed }[e] || T.badTheme);
  }
  await themesChanged();
  const w = document.querySelector(`#pop .world[data-theme="${t.id}"]`);
  await setTheme(t.id, w || $("#bTheme"));
  toast(T.themeInstalled(t.name[root.lang] || t.name.en));
}
function settingsHtml() {
  const pick = (k, list) => `<select data-k="${k}" aria-label="${k}">${list.map(([v, t]) => `<option value="${v}"${cfg[k] === v ? " selected" : ""}>${t}</option>`).join("")}</select>`;
  const sw = k => `<input type="checkbox" class="sw" data-k="${k}"${cfg[k] ? " checked" : ""}>`;
  const row = (t, c, note) => `<label class="opt"><span>${t}${note ? `<small>${note}</small>` : ""}</span>${c}</label>`;
  return row(T.language, pick("lang", [["", T.system], ["es", "Español"], ["en", "English"], ["fr", "Français"]]))
    + row(T.caseSize, `<input type="range" data-k="size" min="110" max="230" step="6" value="${cfg.size}">`)
    + row(T.after, pick("after", [...(onWindows ? [["hide", T.hideIt]] : []), ["minimize", T.minimizeIt], ["close", T.closeIt], ["none", T.nothing]]))
    + (onWindows ? row(T.noLauncher, sw("directFirst"), T.noLauncherNote) + row(T.closeSteam, sw("closeSteam"), T.closeSteamNote) + row(T.tray, sw("tray"), T.trayNote)
      + row(T.startup, `<input type="checkbox" class="sw" data-startup${startup ? " checked" : ""}>`) + (startup ? row(T.startHidden, `<input type="checkbox" class="sw" data-k="startHidden"${cfg.tray && cfg.startHidden ? " checked" : ""}${cfg.tray ? "" : " disabled"}>`, cfg.tray ? T.startHiddenNote : T.needsTray(T.tray)) : "") : "")
    + row(T.motion, sw("motion")) + row(T.online, sw("online"), T.onlineNote) + (onWindows ? row(T.updates, sw("updates"), T.updatesNote(version)) : "") + (locked || showHidden || games.some(isHidden) ? row(T.hiddenGames, `<button class="btn sm" data-do="hidden">${showHidden ? T.hide : T.reveal}</button>`, T.hiddenNote) : "")
    + row(T.password, `<button class="btn sm" data-do="password">${locked ? T.change : T.set}</button>`, T.passwordNote)
    + `<div class="acts"><button class="btn" data-do="add">${icon("add")}${T.addGame}</button><button class="btn" data-do="rescan">${icon("refresh")}${T.rescan}</button>${onWindows ? `<button class="btn" data-do="update">${icon("download")}${T.checkNow}</button>` : ""}</div>`;
}
function changed(e) {
  const k = e.target.dataset.k;
  if ("startup" in e.target.dataset) return setStartup(e.target.checked);
  if (!k) return;
  cfg[k] = e.target.type === "checkbox" ? e.target.checked : k === "size" ? +e.target.value : e.target.value;
  save(); applyLook();
  if (k === "lang" || k === "tray") putTray();
  if (k === "tray" && startup) $("#pop").innerHTML = settingsHtml();
  if (k === "lang") { $("#pop").innerHTML = settingsHtml(); if (!$("#update").hidden) updateBar(); }
  if (k === "updates" && cfg.updates) checkUpdate();
  if (k === "online") covers();
  current ? openDetail(current, true) : render();
}
function menu(g, x, y, key) {
  const fav = has(cfg.favorites, g.id), hid = isHidden(g);
  const list = [["play", "play", T.play], ["details", "shelves", T.details], ["fav", fav ? "star_on" : "star", fav ? T.unfavorite : T.favorite], ["cover", "image", T.cover], ["wide", "image", T.wide]];
  if (g.dir) list.push(["folder", "folder_open", T.folder]);
  list.push(["hide", hid ? "visibility" : "visibility_off", hid ? T.show : T.hide]);
  if (cfg.order[key]) list.push(["unsort", "refresh", T.unsort]);
  showPop("menu", menuHtml(list), x, y);
  menuActs(g, key);
}
const menuHtml = list => list.map(([a, i, t]) => `<button data-act="${a}">${icon(i)}${t}</button>`).join("");
function menuActs(g, key) {
  $("#pop").querySelectorAll("[data-act]").forEach(b => b.onclick = () => { closePop(); if (b.dataset.act === "unsort") { delete cfg.order[key]; save(); render(); } else act(b.dataset.act, g); });
  $("#pop button").focus({ focusVisible: false });
}
/** The cover and the wide picture behind the page are chosen apart. */
function pictures(g) {
  const mine = p => p && /[\\/]covers[\\/]/.test(p), from = $("#detail [data-act=pictures]");
  if (popFrom === from) return closePop();
  const list = [["cover", "image", T.cover], ["wide", "image", T.wide]];
  if (mine(g.cover)) list.push(["resetCover", "refresh", T.resetCover]);
  if (mine(g.hero)) list.push(["resetWide", "refresh", T.resetWide]);
  if (mine(g.cover) || mine(g.hero)) list.push(["where", "folder_open", T.whereImages]);
  under(from, "menu", menuHtml(list));
  menuActs(g);
}
function doIt(name) {
  if (name === "clear") { $("#q").value = ""; render(); $("#q").focus(); }
  if (name === "add") addGame();
  if (name === "theme") installTheme();
  if (name === "themes") invoke("open_themes").catch(() => toast(T.themeFailed));
  if (name === "hidden") revealHidden();
  if (name === "password") editPassword();
  if (name === "update") { closePop(); checkUpdate(true); }
  if (name === "rescan") { closePop(); scan(true); }
}

/* Events */
document.querySelectorAll("[data-i]").forEach(e => e.innerHTML = icon(e.dataset.i));
$("#wMin").onclick = () => win.minimize();
$("#wMax").onclick = () => win.toggleMaximize();
$("#wX").onclick = async () => { if (saving) await flush(); win.close(); };
$("#bTheme").onclick = themes;
$("#bSet").onclick = e => {
  under(e.currentTarget, "set", settingsHtml());
};
$("#pop").addEventListener("input", changed);
$("#pop").addEventListener("change", e => { if ("share" in e.target.dataset) shareTheme(e.target.checked); });
$("#pop").addEventListener("input", e => {
  const [slot, k] = (e.target.dataset.mine || "").split(".");
  if (!mine[slot]) return;
  mine = { ...mine, [slot]: { ...mine[slot], [k]: +e.target.value } };
  paintScene(); keepMine(300);
});
$("#pop").addEventListener("click", e => {
  const b = e.target.closest("button"), d = b?.dataset;
  if (!b) return;
  if (b.matches(".world")) setTheme(d.theme, b, e.clientX, e.clientY);
  if (d.pick) choosePicture(d.pick);
  if (d.drop) dropPicture(d.drop);
  if ("side" in d) { mine = { ...mine, character: { ...mine.character, side: mine.character.side === "left" ? "right" : "left" } }; keepNow(); paintScene(); repaintThemes(); }
});
$("#q").oninput = () => current ? closeDetail() : render();
$("#nav").onclick = e => {
  const b = e.target.closest("button");
  if (!b) return;
  if (b.dataset.tab) tab = b.dataset.tab;
  if (b.dataset.sort) { cfg.sort = b.dataset.sort; save(); }
  const key = b.dataset.tab ? "tab" : "sort", val = b.dataset[key];
  render(true);
  document.querySelector(`[data-${key}="${val}"]`)?.focus({ focusVisible: false });
};
async function visit(source) {
  toast(T.opening(sourceName(source)));
  try { await invoke("open_launcher", { source }); } catch (e) { console.error(e); toast(T.failed(sourceName(source))); }
}
$("#wall").onclick = e => {
  const l = e.target.closest("[data-launcher]");
  if (l) return visit(l.dataset.launcher);
  const it = e.target.closest(".item"), g = it && find(it.dataset.id);
  if (!g) return;
  if (e.target.closest(".go")) play(g);
  else if (e.target.closest(".case")) { it.querySelector(".case").focus({ focusVisible: false }); openDetail(g.id); }
};
$("#detail").onclick = e => {
  const g = find(current), a = e.target.closest("[data-act]"), s = e.target.closest("[data-shelf]");
  if (a) act(a.dataset.act, g);
  if (s) {
    const ids = cfg.shelves[s.dataset.shelf];
    toggle(ids, g.id);
    if (!ids.length) { delete cfg.shelves[s.dataset.shelf]; delete cfg.order["shelf:" + s.dataset.shelf]; }
    save(); openDetail(current, true);
  }
};
// Without a wide picture of its own, a wide cover does as background; an upright one is only a wash of color.
$("#detail").addEventListener("load", e => {
  const i = e.target;
  if (!i.matches("#hero img.wait")) return;
  i.classList.toggle("soft", i.naturalWidth < 1000 || i.naturalWidth < i.naturalHeight * 1.2);
  i.classList.remove("wait");
}, true);
$("#detail").addEventListener("pointermove", e => {
  const c = $("#detail .big .case");
  if (!c || !cfg.motion) return;
  c.style.setProperty("--rx", ((e.clientX / innerWidth - .5) * 22).toFixed(1) + "deg");
  c.style.setProperty("--ry", ((.5 - e.clientY / innerHeight) * 9).toFixed(1) + "deg");
});
document.addEventListener("click", e => { const d = e.target.closest("[data-do]"); if (d) doIt(d.dataset.do); });
document.addEventListener("pointerdown", e => {
  if (!$("#pop").hidden && !e.target.closest("#pop") && !e.target.closest("[aria-expanded=true]")) closePop();
});
document.addEventListener("contextmenu", e => {
  if (e.target.matches("input")) return;
  e.preventDefault();
  const it = e.target.closest(".item");
  if (it && !drag) menu(find(it.dataset.id), e.clientX, e.clientY, it.parentElement.dataset.key);
});
document.addEventListener("keydown", e => {
  const typing = e.target.matches("input:not([type=checkbox], [type=range]), select");
  if (e.key === "Escape") {
    if (drag) return drop(false);
    if (!$("#pop").hidden) closePop();
    else if (current) closeDetail();
    else if ($("#q").value) { $("#q").value = ""; render(); }
    return;
  }
  if (e.key === "F5" || (e.ctrlKey && "rR".includes(e.key))) { e.preventDefault(); return scan(true); }
  if (e.key === "Enter" && e.target.id === "newShelf") {
    const n = e.target.value.trim();
    if (!n) return;
    const key = Object.keys(cfg.shelves).find(k => plain(k) === plain(n)) || n;
    const ids = cfg.shelves[key] ||= [];
    if (!has(ids, current)) ids.push(current);
    save(); openDetail(current, true); return $("#newShelf").focus();
  }
  if (e.target.id === "q" && (e.key === "ArrowDown" || e.key === "Enter")) { e.preventDefault(); return document.querySelector(".case")?.focus(); }
  if (typing) return;
  const menuOpen = $("#pop").classList.contains("menu") && !$("#pop").hidden;
  if (menuOpen && ["ArrowDown", "ArrowUp"].includes(e.key)) {
    e.preventDefault();
    const b = [...document.querySelectorAll("#pop button")], i = b.indexOf(document.activeElement);
    return b[(i + (e.key === "ArrowDown" ? 1 : -1) + b.length) % b.length].focus();
  }
  if (current && $("#pop").hidden && ["ArrowLeft", "ArrowRight"].includes(e.key) && !e.altKey) { e.preventDefault(); return step(e.key === "ArrowLeft" ? -1 : 1); }
  if (current || !$("#pop").hidden) return;
  if (e.altKey && ["ArrowLeft", "ArrowRight"].includes(e.key)) { e.preventDefault(); return nudge(e.key === "ArrowLeft" ? -1 : 1); }
  if (e.key.startsWith("Arrow")) { e.preventDefault(); return move(e.key); }
  // Typing anywhere starts a search.
  if (e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.altKey && !e.metaKey) $("#q").focus();
});
/** Goes to the nearest case in that direction. */
function move(key) {
  const all = [...document.querySelectorAll(".item")], from = document.activeElement.closest(".item");
  if (!from) return all[0]?.querySelector(".case").focus();
  const pos = i => { const r = i.getBoundingClientRect(); return [r.left, r.top]; };
  const [x, y] = pos(from), i = all.indexOf(from);
  let to;
  if (key === "ArrowRight") to = all[i + 1];
  else if (key === "ArrowLeft") to = all[i - 1];
  else {
    const dir = key === "ArrowDown" ? 1 : -1;
    to = all.filter(a => (pos(a)[1] - y) * dir > 10).sort((a, b) => Math.abs(pos(a)[1] - y) - Math.abs(pos(b)[1] - y) || Math.abs(pos(a)[0] - x) - Math.abs(pos(b)[0] - x))[0];
  }
  if (!to) return;
  to.querySelector(".case").focus({ preventScroll: true });
  to.scrollIntoView({ block: "nearest", behavior: root.classList.contains("still") ? "auto" : "smooth" });
}
let resizing;
addEventListener("resize", () => { closePop(); placeCharacter(); clearTimeout(resizing); resizing = setTimeout(() => current || render(), 120); });
// Coming back from installing something: look again, at most once every 15 seconds.
addEventListener("focus", () => { if (lastScan && Date.now() - lastScan > 15000) scan(); });

(async () => {
  cfg = { ...cfg, ...await invoke("load_config").catch(() => null) };
  delete cfg.showHidden;
  [locked] = await Promise.all([invoke("has_password").catch(() => true), loadThemes()]);
  window.__TAURI__.event?.listen("themes", themesChanged);
  window.__TAURI__.event?.listen("tucked", e => onTucked(e.payload));
  window.__TAURI__.event?.listen("asked", playAsked);
  tucked = !!await invoke("is_quiet").catch(() => false);
  askStartup();
  paintScene();
  delete cfg.noLauncher; // before 0.3.3, when going without the launcher was the default
  applyLook(); putTray(); render(); await scan();
  await playAsked();
  if (tucked) invoke("rest");
  version = await window.__TAURI__.app?.getVersion().catch(() => "") || "";
  if (onWindows && cfg.updates) checkUpdate();
})();
