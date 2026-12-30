/* Arranging a shelf by hand: a case is dragged along its own shelf and the others make room.
   Nothing moves in the page until it lands; until then every case only slides with a transform. */
let drag = null, dragged = false;

/** The person's order first; what is not in it goes after, by name. */
function arrange(key, list, otherwise = byName) {
  const order = cfg.order[key];
  if (!order) return list.sort(otherwise);
  const at = new Map(order.map((id, i) => [id, i]));
  return list.sort((a, b) => (at.get(a.id) ?? 1e9) - (at.get(b.id) ?? 1e9) || byName(a, b));
}
/** Saves the order that is seen. Games out of sight now, such as hidden ones, stay behind the one they followed. */
function keepOrder(key, seen) {
  const old = cfg.order[key] || [], order = seen.slice();
  old.forEach((id, i) => { if (!has(seen, id)) order.splice(i ? order.indexOf(old[i - 1]) + 1 : 0, 0, id); });
  cfg.order[key] = order;
  save();
}
const still = () => root.classList.contains("still");
const casesOf = row => [...row.querySelectorAll(":scope > .item")];

function lift(e, item, start) {
  const row = item.parentElement, items = casesOf(row), slots = items.map(i => ({ x: i.offsetLeft, y: i.offsetTop })), from = items.indexOf(item), r = row.getBoundingClientRect();
  closePop();
  $("#wall").classList.remove("enter");
  $("#wall").classList.add("sorting"); root.classList.add("grabbing");
  item.classList.add("drag");
  item.querySelector(".case").setPointerCapture(e.pointerId);
  drag = {
    item, row, items, slots, from, to: from, x: e.clientX, y: e.clientY, last: performance.now(),
    grab: { x: start.x - r.left - slots[from].x, y: start.y - r.top - slots[from].y }, at: { ...slots[from] },
    maxX: Math.max(...slots.map(s => s.x)), maxY: slots.at(-1).y,
  };
  dragged = true;
  drag.frame = requestAnimationFrame(follow);
}
/** Past the ends of its shelf the case resists, since it cannot leave. */
const soft = (v, min, max) => v < min ? min - 46 * (1 - Math.exp((v - min) / 180)) : v > max ? max + 46 * (1 - Math.exp((max - v) / 180)) : v;
const slide = (item, x, y) => { item.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`; };

function follow(now) {
  const d = drag, main = $("#main"), m = main.getBoundingClientRect(), dt = Math.min(50, now - d.last);
  d.last = now;
  const edge = d.y < m.top + 70 ? d.y - m.top - 70 : d.y > m.bottom - 70 ? d.y - m.bottom + 70 : 0;
  const r = d.row.getBoundingClientRect(), room = edge < 0 ? r.top < m.top + 60 : r.bottom > m.bottom;
  if (edge && room) main.scrollTop += Math.max(-70, Math.min(70, edge)) * dt / 90;
  const top = d.row.getBoundingClientRect().top;
  const x = soft(d.x - r.left - d.grab.x, d.slots[0].x, d.maxX), y = soft(d.y - top - d.grab.y, d.slots[0].y, d.maxY);
  const k = still() ? 1 : 1 - Math.exp(-dt / 45), lag = x - d.at.x;
  d.at.x += lag * k; d.at.y += (y - d.at.y) * k;
  slide(d.item, d.at.x - d.slots[d.from].x, d.at.y - d.slots[d.from].y);
  d.item.style.setProperty("--lean", (still() ? 0 : Math.max(-9, Math.min(9, lag * .16))).toFixed(2) + "deg");
  let best = d.to, near = Infinity;
  d.slots.forEach((s, i) => {
    // The place it already has pulls a little more, so it does not flicker between two.
    const far = Math.hypot(s.x - x, s.y - y) - (i === d.to ? 14 : 0);
    if (far < near) { near = far; best = i; }
  });
  if (best !== d.to) { d.to = best; makeRoom(d); }
  d.frame = requestAnimationFrame(follow);
}
function makeRoom(d) {
  d.items.forEach((el, i) => {
    if (i === d.from) return;
    const j = i > d.from && i <= d.to ? i - 1 : i < d.from && i >= d.to ? i + 1 : i;
    slide(el, d.slots[j].x - d.slots[i].x, d.slots[j].y - d.slots[i].y);
  });
}
function drop(keep) {
  const d = drag;
  if (!d || d.landing) return;
  cancelAnimationFrame(d.frame);
  root.classList.remove("grabbing");
  if (!keep) { d.to = d.from; makeRoom(d); }
  d.item.classList.replace("drag", "land");
  d.item.style.setProperty("--lean", "0deg");
  slide(d.item, d.slots[d.to].x - d.slots[d.from].x, d.slots[d.to].y - d.slots[d.from].y);
  d.landing = setTimeout(land, still() ? 0 : 330);
}
/** The page takes the new order at the moment when it looks exactly the same. */
function land() {
  const d = drag;
  if (!d) return;
  clearTimeout(d.landing);
  drag = null;
  $("#wall").classList.remove("sorting");
  d.item.classList.remove("land");
  d.items.forEach(i => { i.style.transform = ""; i.style.removeProperty("--lean"); });
  if (d.to !== d.from) {
    d.items.splice(d.to, 0, ...d.items.splice(d.from, 1));
    reorder(d.row, d.items);
  }
  if (d.late) render();
}
function reorder(row, items) {
  const focused = document.activeElement;
  row.prepend(...items);
  if (row.contains(focused)) focused.focus({ preventScroll: true, focusVisible: false });
  keepOrder(row.dataset.key, items.map(i => i.dataset.id));
}
/** The same from the keyboard: one place to a side. */
function nudge(by) {
  const item = document.activeElement.closest(".item"), row = item?.closest(".row[data-key]");
  if (!row || drag) return;
  const items = casesOf(row), i = items.indexOf(item), j = i + by;
  if (j < 0 || j >= items.length) return;
  const was = items.map(e => [e, e.offsetLeft, e.offsetTop]);
  items.splice(j, 0, ...items.splice(i, 1));
  reorder(row, items);
  item.querySelector(".case").focus({ preventScroll: true });
  if (!still()) for (const [e, x, y] of was) {
    if (e.offsetLeft !== x || e.offsetTop !== y) e.animate([{ transform: `translate(${x - e.offsetLeft}px, ${y - e.offsetTop}px)` }, { transform: "none" }], { duration: 260, easing: "cubic-bezier(.2, .8, .2, 1)" });
  }
  item.scrollIntoView({ block: "nearest" });
}

document.querySelector("#wall").addEventListener("pointerdown", e => {
  dragged = false;
  const item = e.target.closest(".case")?.closest(".row[data-key] > .item");
  // Touch keeps scrolling the page.
  if (e.button || e.pointerType === "touch" || !item) return;
  if (drag) land();
  if (!item.isConnected || casesOf(item.parentElement).length < 2) return;
  const start = { x: e.clientX, y: e.clientY }, wait = new AbortController(), on = (type, f) => addEventListener(type, f, { signal: wait.signal });
  // The click that follows comes before the timer.
  const end = keep => { wait.abort(); drop(keep); setTimeout(() => { dragged = false; }); };
  on("pointermove", m => {
    if (m.pointerId !== e.pointerId) return;
    if (drag) { drag.x = m.clientX; drag.y = m.clientY; }
    else if (!item.isConnected) wait.abort();
    else if (Math.hypot(m.clientX - start.x, m.clientY - start.y) > 6) lift(m, item, start);
  });
  on("pointerup", u => { if (u.pointerId === e.pointerId) end(true); });
  on("pointercancel", () => end(false));
  on("blur", () => end(false));
  on("resize", () => { end(false); land(); });
});
document.querySelector("#wall").addEventListener("dragstart", e => e.preventDefault());
// The click that ends a drag does not open the game.
document.querySelector("#wall").addEventListener("click", e => { if (dragged) { dragged = false; e.stopImmediatePropagation(); } }, true);
