// kOpen Store web app. Every page is drawn from /api/books.

const app = document.getElementById("app");
const KEY = document.body.dataset.key;
const PER_PAGE = 24;
let books = [];
let shelves = [];

const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const cover = (id, w = 355, h = 530) => `/${KEY}/covers/${encodeURIComponent(id)}/${w}/${h}/false/image.jpg${byId(id)?.cover_v ? "?v=" + byId(id).cover_v : ""}`;
const byId = (id) => books.find((b) => b.id === id);
const enc = encodeURIComponent;
const size = (n) => (n > 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB");
const when = (s) => (s ? new Date(s * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" }) : "");
const pct = (b) => Math.round(b.percent);
const STATE = { unread: "Unread", reading: "Reading", finished: "Finished" };
const plural = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;

function toast(text) {
  const t = document.getElementById("toast");
  t.textContent = text;
  t.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => (t.hidden = true), 2500);
}

const star = (on) => `<svg viewBox="0 0 24 24" fill="${on ? "currentColor" : "none"}" stroke="currentColor" stroke-width="1.6"><path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"/></svg>`;

function stars(rating, big = false) {
  const label = rating ? `Rated ${rating} out of 5` : "Not rated";
  return `<span class="stars${big ? " big" : ""}" role="img" aria-label="${label}">${[1, 2, 3, 4, 5].map((n) => star(rating >= n)).join("")}</span>`;
}

const coverBox = (b, w = 300, h = 450) =>
  `<div class="cover"><span class="fallback">${esc(b.title)}</span><img src="${cover(b.id, w, h)}" alt="" loading="lazy"></div>`;

const stateLine = (b) => (b.status === "reading" ? `${pct(b)}% read` : STATE[b.status]);
const seriesLine = (b) => (b.series ? `Book ${esc(b.series.number)} · <a href="/store/series/${enc(b.series.id)}">${esc(b.series.name)}</a>` : "");
const authorLink = (b) => (b.author ? `<a href="/store/author/${enc(b.author)}">${esc(b.author)}</a>` : "Unknown author");

function card(b) {
  const foot = b.status === "reading" ? `<progress class="meter" max="100" value="${pct(b)}"></progress>` : `<span class="state">${STATE[b.status]}</span>`;
  return `<a class="card" href="/store/book/${enc(b.id)}">${coverBox(b)}<span class="title">${esc(b.title)}</span><span class="who">${esc(b.author)}</span>${foot}</a>`;
}

function shelf(title, list, more) {
  if (!list.length) return "";
  return `<section class="shelf"><div class="shelf-head"><h2>${esc(title)}</h2>${more ? `<a href="${more}">See all →</a>` : ""}</div><div class="row">${list.slice(0, 20).map(card).join("")}</div></section>`;
}

const sorters = {
  added: (a, b) => b.added - a.added,
  title: (a, b) => a.title.localeCompare(b.title),
  "title-desc": (a, b) => b.title.localeCompare(a.title),
  author: (a, b) => a.author.localeCompare(b.author) || a.title.localeCompare(b.title),
  rating: (a, b) => (b.rating || 0) - (a.rating || 0),
  progress: (a, b) => b.percent - a.percent,
  series: (a, b) => (a.series?.number ?? 0) - (b.series?.number ?? 0),
};

function matches(b, q) {
  const hay = `${b.title} ${b.author} ${b.series?.name ?? ""}`.toLowerCase();
  return q.toLowerCase().split(/\s+/).filter(Boolean).every((w) => hay.includes(w));
}

function strip(html) {
  return new DOMParser().parseFromString(html || "", "text/html").body.textContent;
}

function groups(key) {
  const map = new Map();
  for (const b of [...books].sort((x, y) => x.added - y.added)) {
    const k = key(b);
    if (k) (map.get(k) ?? map.set(k, []).get(k)).push(b);
  }
  return map;
}

function title(text) { document.title = text ? `${text} - kOpen Store` : "kOpen Store"; }

// home

function hero(b) {
  return `<section class="hero">
    <img class="hero-bg" src="${cover(b.id, 300, 450)}" alt="">
    <a href="/store/book/${enc(b.id)}">${coverBox(b)}</a>
    <div>
      <p class="eyebrow">Continue reading</p>
      <h1>${esc(b.title)}</h1>
      <p class="by">by ${authorLink(b)}${b.series ? ` · ${seriesLine(b)}` : ""}</p>
      <div class="hero-meter"><progress class="meter" max="100" value="${pct(b)}"></progress><span>${pct(b)}%</span></div>
      <div class="hero-actions">
        ${b.drm ? `<span class="badge">Kobo only</span>` : `<a class="btn primary" href="/read/${enc(b.id)}">Keep reading</a>`}
        <a class="btn" href="/store/book/${enc(b.id)}">Details</a>
      </div>
    </div>
  </section>`;
}

function home() {
  title("");
  if (!books.length) {
    app.innerHTML = `<section class="hero welcome"><div><p class="eyebrow">Welcome</p><h1>Your shelf is empty</h1><p>Add EPUB, CBZ or PDF files and they turn up here and on your Kobo after the next sync.</p><a class="btn primary" href="/store/add">Add your first book</a></div></section>`;
    return;
  }
  const reading = books.filter((b) => b.status === "reading").sort((a, b) => b.percent - a.percent);
  const recent = [...books].sort(sorters.added);
  const rated = books.filter((b) => b.rating).sort(sorters.rating);
  const series = [...groups((b) => b.series?.id).values()].filter((l) => l.length > 1).sort((a, b) => b.length - a.length).slice(0, 4);

  const top = reading[0] || recent[0];
  const heroHtml = reading.length ? hero(top) : `<section class="hero welcome"><div><p class="eyebrow">${plural(books.length, "book")} on your shelf</p><h1>What will you read next?</h1><p>Pick something below, or open it on your Kobo. Progress follows you either way.</p><a class="btn primary" href="/store/library?status=unread">Browse unread</a></div></section>`;

  app.innerHTML =
    heroHtml +
    shelf("Continue reading", reading.slice(1), "/store/library?status=reading") +
    shelf("Recently added", recent, "/store/library?sort=added") +
    because() +
    shelf("Your top rated", rated, "/store/library?sort=rating") +
    series.map((l) => shelf(l[0].series.name, l.sort(sorters.series), `/store/series/${enc(l[0].series.id)}`)).join("") +
    shelf("Not started", books.filter((b) => b.status === "unread"), "/store/library?status=unread") +
    shelf("Finished", books.filter((b) => b.status === "finished"), "/store/library?status=finished");
}

// lists

function list(heading, items, params, base, crumbs = "") {
  const status = params.get("status") || "";
  const format = params.get("format") || "";
  const view = params.get("view") || "grid";
  const sort = params.get("sort") || (base.includes("/series/") ? "series" : "added");
  const page = Math.max(1, parseInt(params.get("page") || "1", 10) || 1);

  let found = items.filter((b) => (!status || b.status === status) && (!format || b.format === format));
  found = [...found].sort(sorters[sort] || sorters.added);

  const total = found.length;
  const pages = Math.max(1, Math.ceil(total / PER_PAGE));
  const from = (Math.min(page, pages) - 1) * PER_PAGE;
  const shown = found.slice(from, from + PER_PAGE);

  const link = (changes) => {
    const p = new URLSearchParams(params);
    for (const [k, v] of Object.entries(changes)) v ? p.set(k, v) : p.delete(k);
    if (!("page" in changes)) p.delete("page");
    const s = p.toString();
    return base + (s ? "?" + s : "");
  };

  const count = (s) => items.filter((b) => !s || b.status === s).length;
  const chips = ["", "unread", "reading", "finished"]
    .map((s) => `<a class="chip${s === status ? " on" : ""}" href="${link({ status: s })}">${s ? STATE[s] : "All"} · ${count(s)}</a>`).join("");
  const formats = [...new Set(items.map((b) => b.format))];
  const formatSelect = formats.length > 1
    ? `<select aria-label="Format" data-format><option value="">All formats</option>${formats.map((f) => `<option${f === format ? " selected" : ""}>${esc(f)}</option>`).join("")}</select>` : "";
  const options = [
    ["added", "Date added"], ["title", "Title A-Z"], ["title-desc", "Title Z-A"], ["author", "Author"],
    ["rating", "Rating"], ["progress", "Progress"], ["series", "Series order"],
  ].map(([v, l]) => `<option value="${v}"${v === sort ? " selected" : ""}>${l}</option>`).join("");

  const body = view === "list"
    ? `<ul class="results">${shown.map((b) => `
      <li class="result">
        <a href="/store/book/${enc(b.id)}">${coverBox(b, 200, 300)}</a>
        <div>
          <h3><a href="/store/book/${enc(b.id)}">${esc(b.title)}</a></h3>
          <dl><dd>by ${authorLink(b)}</dd>${b.series ? `<dd>${seriesLine(b)}</dd>` : ""}</dl>
          ${stars(b.rating)}
          <p class="synopsis">${esc(strip(b.description))}</p>
        </div>
        <div class="side">
          <span class="state">${stateLine(b)}</span>
          ${b.drm ? `<span class="badge">Kobo only</span>` : `<a class="btn primary" href="/read/${enc(b.id)}">${b.status === "reading" ? "Continue" : "Read"}</a>`}
        </div>
      </li>`).join("")}</ul>`
    : `<ul class="grid">${shown.map((b) => `<li>${card(b)}</li>`).join("")}</ul>`;

  let pager = "";
  if (pages > 1) {
    const nums = [];
    for (let n = 1; n <= pages; n++) {
      if (n === 1 || n === pages || Math.abs(n - page) <= 2) nums.push(n === page ? `<span class="on">${n}</span>` : `<a href="${link({ page: String(n) })}">${n}</a>`);
      else if (nums[nums.length - 1] !== "<span>…</span>") nums.push("<span>…</span>");
    }
    const prev = page > 1 ? `<a href="${link({ page: String(page - 1) })}" aria-label="Previous page">‹</a>` : "";
    const next = page < pages ? `<a href="${link({ page: String(page + 1) })}" aria-label="Next page">›</a>` : "";
    pager = `<nav class="pages">${prev}${nums.join("")}${next}</nav>`;
  }

  app.innerHTML = `
    ${crumbs}
    <div class="page-head"><h1>${esc(heading)}</h1>
      <div class="view"><a class="${view === "grid" ? "on" : ""}" href="${link({ view: "" })}">Grid</a><a class="${view === "list" ? "on" : ""}" href="${link({ view: "list" })}">List</a></div>
    </div>
    <div class="filters">${chips}<span class="spacer"></span>${formatSelect}<select aria-label="Sort by" data-sort>${options}</select></div>
    <p class="count">${total ? `Showing ${from + 1} - ${from + shown.length} of ${total}` : "Nothing here yet."}</p>
    ${body}${pager}`;

  app.querySelector("[data-sort]").onchange = (e) => go(link({ sort: e.target.value }));
  const f = app.querySelector("[data-format]");
  if (f) f.onchange = (e) => go(link({ format: e.target.value }));
}

const back = (href, label) => `<div class="crumbs"><a href="${href}">${label}</a></div>`;

function library(params) { title("My Books"); list("My Books", books, params, "/store/library"); }

function search(params) {
  const q = params.get("q") || "";
  document.querySelector(".search input").value = q;
  title(q || "Search");
  list(q ? `“${q}”` : "All books", q ? books.filter((b) => matches(b, q)) : books, params, "/store/search");
  if (q.trim().length >= 3) insideBooks(q.trim());
}

function seriesIndex() {
  title("Series");
  const all = [...groups((b) => b.series?.id).values()].sort((a, b) => a[0].series.name.localeCompare(b[0].series.name));
  app.innerHTML = `<div class="page-head"><h1>Series</h1></div>
    ${all.length ? `<ul class="tiles">${all.map((l) => {
      const s = [...l].sort(sorters.series);
      const done = l.filter((b) => b.status === "finished").length;
      return `<li><a class="tile" href="/store/series/${enc(s[0].series.id)}"><div class="fan">${s.slice(0, 3).map((b) => coverBox(b, 120, 180)).join("")}</div><div><b>${esc(s[0].series.name)}</b><span>${plural(l.length, "book")} · ${done} finished</span></div></a></li>`;
    }).join("")}</ul>` : `<p class="empty">No series yet. Books with series info show up here.</p>`}`;
}

function authorsIndex() {
  title("Authors");
  const all = [...groups((b) => b.author).entries()].sort((a, b) => a[0].localeCompare(b[0]));
  app.innerHTML = `<div class="page-head"><h1>Authors</h1></div>
    <ul class="tiles">${all.map(([name, l]) => `<li><a class="tile" href="/store/author/${enc(name)}"><span class="avatar">${esc(name.trim()[0] || "?")}</span><div><b>${esc(name)}</b><span>${plural(l.length, "book")}</span></div></a></li>`).join("")}</ul>`;
}

function series(id, params) {
  const items = books.filter((b) => b.series?.id === id);
  if (!items.length) return missing();
  title(items[0].series.name);
  list(items[0].series.name, items, params, `/store/series/${enc(id)}`, back("/store/series", "← All series"));
}

function author(name, params) {
  const items = books.filter((b) => b.author === name);
  if (!items.length) return missing();
  title(name);
  list(name, items, params, `/store/author/${enc(name)}`, back("/store/authors", "← All authors"));
}

function missing() {
  title("Not found");
  app.innerHTML = `<div class="empty"><h1>Not found</h1><p><a href="/store">Back home</a></p></div>`;
}

// book

function book(id) {
  const b = byId(id);
  if (!b) return missing();
  title(b.title);

  const file = `${b.title.replace(/[^\w\- ]+/g, "").trim() || "book"}.${b.format === "KEPUB" ? "kepub.epub" : "epub"}`;
  const others = b.series ? books.filter((x) => x.series?.id === b.series.id && x.id !== b.id).sort(sorters.series) : [];
  const more = books.filter((x) => x.author === b.author && x.id !== b.id);
  const text = strip(b.description);

  app.innerHTML = `
    <div class="crumbs"><a href="/store/library">My Books</a>${b.series ? ` / <a href="/store/series/${enc(b.series.id)}">${esc(b.series.name)}</a>` : ""}</div>
    <div class="book">
      ${coverBox(b, 355, 530)}
      <div class="info">
        <h1>${esc(b.title)}</h1>
        ${stars(b.rating)}
        <p class="by">by ${authorLink(b)}</p>
        ${b.series ? `<p class="by">${seriesLine(b)}</p>` : ""}
        <div class="desc${text.length > 600 ? " short" : ""}">${text ? `<p>${esc(text)}</p>` : `<p class="muted">No synopsis.</p>`}</div>
        ${text.length > 600 ? `<button class="more" data-more>See more</button>` : ""}
      </div>
      <aside class="box">
        <span class="big">${stateLine(b)}</span>
        ${b.status === "reading" ? `<progress class="meter" max="100" value="${pct(b)}"></progress>` : ""}
        ${b.drm ? `<span class="badge">Kobo only</span><p class="muted">This book has DRM. It opens on your Kobo, not in the browser.</p>` : `<a class="btn primary block" href="/read/${enc(b.id)}">${b.status === "reading" ? "Continue reading" : "Read now"}</a>`}
        <a class="btn block" href="/${KEY}/download/${enc(b.id)}/${enc(b.format)}/${enc(file)}" download>Download ${esc(b.format)}</a>
        ${nextInSeries(b) ? `<a class="btn block" href="/store/book/${enc(nextInSeries(b).id)}">Next in series: ${esc(nextInSeries(b).title)}</a>` : ""}
        <p class="muted">Sync your Kobo to get it in My Books.</p>
      </aside>
    </div>

    <section class="about">
      <h2>About this book</h2>
      <div class="stats">
        <div><b>${size(b.size)}</b><span>File size</span></div>
        <div><b>${esc(b.format)}</b><span>Format</span></div>
        <div><b>${b.status === "reading" ? pct(b) + "%" : STATE[b.status]}</b><span>Progress</span></div>
        <div><b>${when(b.added)}</b><span>Added</span></div>
        ${b.minutes ? `<div><b>${hours(b.minutes)}</b><span>Time reading</span></div>` : ""}
        ${b.remaining && b.status === "reading" ? `<div><b>${hours(b.remaining)}</b><span>Left to read</span></div>` : ""}
        ${b.first ? `<div><b>${when(b.first)}</b><span>Started</span></div>` : ""}
        ${b.last && b.status !== "unread" ? `<div><b>${when(b.last)}</b><span>Last read</span></div>` : ""}
      </div>
      <details class="fold" open><summary>Book details</summary>
        <table class="facts">
          <tr><th>Title</th><td>${esc(b.title)}</td></tr>
          <tr><th>Author</th><td>${esc(b.author)}</td></tr>
          ${b.series ? `<tr><th>Series</th><td>${esc(b.series.name)}, book ${esc(b.series.number)}</td></tr>` : ""}
          <tr><th>File format</th><td>${esc(b.format)}${b.drm ? " (DRM)" : ""}</td></tr>
          <tr><th>File size</th><td>${size(b.size)}</td></tr>
        </table>
      </details>
      <details class="fold"><summary>How to read</summary><p class="muted">Read it here in the browser, or sync your Kobo. Progress is shared between both.</p></details>
    </section>

    ${shelf("In this series", others, b.series ? `/store/series/${enc(b.series.id)}` : "")}
    ${shelf(`More by ${b.author}`, more, `/store/author/${enc(b.author)}`)}
    ${shelf("You might also like", similar(b), "")}

    <section class="panel in-collections"><h2>Collections</h2><div data-collections></div></section>

    ${b.editable ? `<section class="panel"><h2>Edit this book</h2><div data-editbox></div></section>` : ""}

    <section class="review"><h2>Your rating and review</h2><div data-review></div></section>`;

  const btn = app.querySelector("[data-more]");
  if (btn) btn.onclick = () => { app.querySelector(".desc").classList.remove("short"); btn.remove(); };
  reviewBox(b);
  collectionBox(b);
  if (b.editable) editBox(b);
}

function reviewBox(b, editing = false) {
  const el = app.querySelector("[data-review]");
  const has = b.rating || b.review_title || b.review_body;

  if (has && !editing) {
    el.innerHTML = `<div class="mine">${stars(b.rating)}<h4>${esc(b.review_title)}</h4><p>${esc(b.review_body)}</p><button class="btn" data-edit>Edit</button></div>`;
    el.querySelector("[data-edit]").onclick = () => reviewBox(b, true);
    return;
  }

  let rating = b.rating || 0;
  el.innerHTML = `
    <form>
      <span class="stars big">${[1, 2, 3, 4, 5].map((n) => `<button type="button" data-n="${n}" aria-label="${n} stars"></button>`).join("")}</span>
      <input name="title" placeholder="Title" maxlength="200" value="${esc(b.review_title)}">
      <textarea name="body" placeholder="What did you think?" maxlength="5000">${esc(b.review_body)}</textarea>
      <div><button class="btn primary">Save</button>${has ? ` <button type="button" class="btn" data-cancel>Cancel</button>` : ""}</div>
    </form>`;

  const paint = () => el.querySelectorAll("[data-n]").forEach((s) => (s.innerHTML = star(+s.dataset.n <= rating)));
  el.querySelectorAll("[data-n]").forEach((s) => (s.onclick = () => { rating = +s.dataset.n === rating ? 0 : +s.dataset.n; paint(); }));
  paint();

  const cancel = el.querySelector("[data-cancel]");
  if (cancel) cancel.onclick = () => reviewBox(b);

  el.querySelector("form").onsubmit = async (e) => {
    e.preventDefault();
    const f = new FormData(e.target);
    const body = { rating: rating || null, title: f.get("title"), body: f.get("body") };
    const res = await fetch(`/api/books/${enc(b.id)}/review`, { method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
    if (!res.ok) return toast("Could not save");
    Object.assign(b, { rating: body.rating, review_title: body.title.trim(), review_body: body.body.trim() });
    toast("Saved");
    book(b.id);
  };
}

// stats

function stats() {
  title("Reading stats");
  const n = (s) => books.filter((b) => b.status === s).length;
  const rated = books.filter((b) => b.rating);
  const avg = rated.length ? (rated.reduce((s, b) => s + b.rating, 0) / rated.length).toFixed(1) : "–";
  const bytes = books.reduce((s, b) => s + b.size, 0);
  const top = [...groups((b) => b.author).entries()].sort((a, b) => b[1].length - a[1].length).slice(0, 8);
  const max = top[0]?.[1].length || 1;
  const months = new Map();
  for (const b of [...books].sort((x, y) => x.added - y.added)) {
    const d = new Date(b.added * 1000);
    const k = d.toLocaleDateString(undefined, { year: "numeric", month: "short" });
    months.set(k, (months.get(k) || 0) + 1);
  }
  const recent = [...months.entries()].slice(-12);
  const mmax = Math.max(1, ...recent.map((m) => m[1]));
  const bar = (label, value, top) => `<div><span>${esc(label)}</span><progress class="meter" max="${top}" value="${value}"></progress><em>${value}</em></div>`;

  app.innerHTML = `
    <div class="page-head"><h1>Reading stats</h1></div>
    <div class="kpis">
      <div><b>${books.length}</b><span>Books</span></div>
      <div><b>${n("finished")}</b><span>Finished</span></div>
      <div><b>${n("reading")}</b><span>In progress</span></div>
      <div><b>${avg}</b><span>Average rating</span></div>
    </div>
    <div class="split">
      <section class="panel"><h2>Top authors</h2><div class="bars">${top.map(([a, l]) => bar(a, l.length, max)).join("")}</div></section>
      <section class="panel"><h2>Books added</h2><div class="bars">${recent.map(([m, c]) => bar(m, c, mmax)).join("")}</div></section>
    </div>
    <section class="panel"><h2>Library</h2><p class="muted">${plural(books.length, "book")}, ${size(bytes)} in total. ${n("unread")} not started yet.</p></section>`;
}

// account

const ago = (s) => (s ? new Date(s * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) : "");
const device = (agent) => {
  const os = /iPhone|iPad/.test(agent) ? "iOS" : /Android/.test(agent) ? "Android" : /Windows/.test(agent) ? "Windows" : /Mac OS/.test(agent) ? "macOS" : /Linux/.test(agent) ? "Linux" : "Unknown";
  const app = /Edg\//.test(agent) ? "Edge" : /Firefox\//.test(agent) ? "Firefox" : /Chrome\//.test(agent) ? "Chrome" : /Safari\//.test(agent) ? "Safari" : "Browser";
  return `${app} on ${os}`;
};

async function send(method, url, body) {
  const res = await fetch(url, { method, headers: body ? { "content-type": "application/json" } : {}, body: body ? JSON.stringify(body) : undefined });
  if (!res.ok) throw new Error((await res.text()) || `Error ${res.status}`);
  return res.status === 204 ? null : res.json();
}

function bind(sel, fn) {
  const el = app.querySelector(sel);
  if (el) el.onclick = (e) => { e.preventDefault(); fn(e); };
}

async function account() {
  title("Account");
  app.innerHTML = `<div class="page-head"><h1>Account</h1></div><p class="muted">Loading…</p>`;
  let me, list, notes;
  try { [me, list, notes] = await Promise.all([send("GET", "/api/me"), send("GET", "/api/me/sessions"), send("GET", "/api/me/notices")]); }
  catch { app.innerHTML = `<p class="muted">Could not load your account.</p>`; return; }
  const linked = new URL(location.href).searchParams.get("linked");
  if (linked) { toast(linked === "ok" ? "Login linked" : "That login belongs to another account"); history.replaceState(null, "", "/store/account"); }

  const providers = me.providers.map((p) => me.logins.includes(p.id)
    ? `<div class="line"><span>${esc(p.name)} <em class="muted">linked</em></span><button class="btn" data-unlink="${esc(p.id)}">Unlink</button></div>`
    : `<div class="line"><span>${esc(p.name)}</span><a class="btn" href="/auth/${enc(p.id)}/start?link=1">Link</a></div>`).join("");

  app.innerHTML = `
    <div class="page-head"><h1>Account</h1><p class="muted">Signed in as <b>${esc(me.username)}</b>${me.role === "admin" ? " · admin" : ""}</p></div>
    <p><a class="btn" href="/api/me/export" download>Download my data</a></p>
    ${notes.length ? `<section class="panel"><h2>Notices</h2>${notes.slice(0, 10).map((n) => `<div class="line${n.read ? "" : " unread"}"><span>${esc(n.text)}</span><em class="muted">${ago(n.t)}</em></div>`).join("")}</section>` : ""}
    <section class="panel">
      <h2>Kobo sync address</h2>
      <p class="muted">Set this as <code>api_endpoint</code> in your Kobo's config, or add it in WayPoint. Keep it private: it works like a password.</p>
      <div class="copy"><code data-sync>••••••••••••••••••••••••</code><button class="btn" data-reveal>Show</button><button class="btn" data-copy>Copy</button></div>
      <p><button class="btn" data-rotate>Make a new address</button></p>
    </section>
    <div class="split">
      <section class="panel"><h2>Profile</h2>
        <form data-profile><label class="field"><span>Display name</span><input name="display" value="${esc(me.display)}" maxlength="60"></label><label class="field"><span>Email${me.mail ? " (for password resets)" : ""}</span><input name="email" type="email" value="${esc(me.email ?? "")}" maxlength="254"></label><button class="btn">Save</button></form>
      </section>
      <section class="panel"><h2>Password</h2>
        <form data-password>
          <label class="field"><span>Current password</span><input type="password" name="current" autocomplete="current-password" required></label>
          <label class="field"><span>New password</span><input type="password" name="new" autocomplete="new-password" minlength="10" required></label>
          <button class="btn">Change password</button>
        </form>
      </section>
    </div>
    <section class="panel"><h2>Two-step sign-in</h2><div data-totp></div></section>
    ${providers ? `<section class="panel"><h2>Linked logins</h2><p class="muted">Sign in with these instead of your password.</p>${providers}</section>` : ""}
    <section class="panel"><h2>Sessions</h2><p class="muted">Browsers signed in to your account.</p>
      ${list.map((s) => `<div class="line"><span>${esc(device(s.agent))} · ${esc(s.ip)}<br><em class="muted">last seen ${ago(s.seen)}</em></span>${s.current ? `<em class="muted">this browser</em>` : `<button class="btn" data-end="${esc(s.id)}">Sign out</button>`}</div>`).join("")}
    </section>
    <div class="split">
      <section class="panel"><h2>Appearance</h2><p class="muted">Light or dark, saved in this browser.</p><button class="btn" data-theme-btn>${theme() === "dark" ? "Use light mode" : "Use dark mode"}</button></section>
      <section class="panel"><h2>Language</h2><p class="muted">Saved in this browser.</p><select data-lang-pick aria-label="Language"><option value="">Same as this browser</option><option value="en" data-noi18n>English</option><option value="fr" data-noi18n>Français</option></select></section>
      <section class="panel"><h2>Session</h2><p class="muted">Sign out of kOpen on this browser.</p><form method="post" action="/logout"><button class="btn">Sign out</button></form></section>
    </div>`;

  if (notes.some((n) => !n.read)) send("POST", "/api/me/notices/read").then(() => document.querySelector(".me").classList.remove("dot")).catch(() => {});
  let sync = me.sync;
  const code = app.querySelector("[data-sync]");
  bind("[data-reveal]", (e) => {
    const shown = e.target.textContent === "Hide";
    code.textContent = shown ? "••••••••••••••••••••••••" : sync;
    e.target.textContent = shown ? "Show" : "Hide";
  });
  bind("[data-copy]", () => navigator.clipboard?.writeText(sync).then(() => toast("Copied"), () => toast("Copy failed")));
  bind("[data-rotate]", async () => {
    const password = prompt("The old address stops working and your Kobo must be set to the new one.\n\nYour password:");
    if (!password) return;
    try { sync = (await send("POST", "/api/me/token", { password })).sync; code.textContent = sync; toast("New address made"); } catch (e) { toast(e.message); }
  });
  app.querySelector("[data-profile]").onsubmit = async (e) => {
    e.preventDefault();
    try { await send("PUT", "/api/me", { display: new FormData(e.target).get("display"), email: new FormData(e.target).get("email") }); toast("Saved"); } catch (e) { toast(e.message); }
  };
  app.querySelector("[data-password]").onsubmit = async (e) => {
    e.preventDefault();
    const f = new FormData(e.target);
    try { await send("POST", "/api/me/password", { current: f.get("current"), new: f.get("new") }); e.target.reset(); toast("Password changed. Other browsers were signed out."); } catch (e) { toast(e.message); }
  };
  app.querySelectorAll("[data-unlink]").forEach((b) => (b.onclick = async () => { await send("DELETE", `/api/me/logins/${enc(b.dataset.unlink)}`).catch(() => {}); account(); }));
  app.querySelectorAll("[data-end]").forEach((b) => (b.onclick = async () => { await send("DELETE", `/api/me/sessions/${enc(b.dataset.end)}`).catch(() => {}); account(); }));
  bind("[data-theme-btn]", () => { toggleTheme(); account(); });
  const langPick = app.querySelector("[data-lang-pick]");
  if (langPick && window.kopenLang) { langPick.value = kopenLang.saved; langPick.onchange = () => kopenLang.set(langPick.value); }
  totpBox(me);
}

function totpBox(me) {
  const box = app.querySelector("[data-totp]");
  if (me.totp) {
    box.innerHTML = `<p class="muted">On. Sign-in asks for a code from your authenticator app. ${plural(me.recovery_left ?? 0, "recovery code")} left.</p><div class="hero-actions"><button class="btn" data-codes>New recovery codes</button><button class="btn" data-off>Turn off</button></div>`;
    box.querySelector("[data-codes]").onclick = async () => {
      const password = prompt("Your old recovery codes stop working.\n\nYour password:");
      if (!password) return;
      try { const r = await send("POST", "/api/me/recovery", { password }); me.recovery_left = r.recovery.length; showCodes(box, r.recovery, me); } catch (e) { toast(e.message); }
    };
    box.querySelector("[data-off]").onclick = async () => {
      const password = prompt("Your password:");
      if (!password) return;
      try { await send("POST", "/api/me/totp/off", { password }); me.totp = false; totpBox(me); toast("Two-step sign-in is off"); } catch (e) { toast(e.message); }
    };
    return;
  }
  box.innerHTML = `<p class="muted">Off. Add a code from an authenticator app (Aegis, 2FAS, Google Authenticator…) to each sign-in.</p><button class="btn" data-on>Set up</button>`;
  box.querySelector("[data-on]").onclick = async () => {
    let s;
    try { s = await send("POST", "/api/me/totp"); } catch (e) { return toast(e.message); }
    box.innerHTML = `
      <p class="muted">Scan this with your authenticator app, or type the key. Then enter the code it shows.</p>
      <img class="qr" src="data:image/svg+xml;base64,${btoa(s.qr)}" alt="QR code for your authenticator app" width="180" height="180">
      <div class="copy"><code>${esc(s.secret.match(/.{1,4}/g).join(" "))}</code><a class="btn" href="${esc(s.uri)}">Open in app</a></div>
      <form data-confirm><label class="field"><span>Code</span><input name="code" inputmode="numeric" autocomplete="one-time-code" required></label><button class="btn primary">Turn on</button></form>`;
    box.querySelector("[data-confirm]").onsubmit = async (e) => {
      e.preventDefault();
      try { const r = await send("PUT", "/api/me/totp", { code: new FormData(e.target).get("code") }); me.totp = true; me.recovery_left = r.recovery.length; showCodes(box, r.recovery, me); } catch (e) { toast(e.message); }
    };
  };
}

// admin

async function admin() {
  title("Admin");
  let users, invites, providers, settings, pending, audit;
  try { [users, invites, providers, settings, pending, audit] = await Promise.all([send("GET", "/api/admin/users"), send("GET", "/api/admin/invites"), send("GET", "/api/admin/providers"), send("GET", "/api/admin/settings"), send("GET", "/api/admin/pending"), send("GET", "/api/admin/audit")]); }
  catch { app.innerHTML = `<p class="muted">Admins only.</p>`; return; }

  app.innerHTML = `
    <div class="page-head"><h1>Admin</h1><p class="muted">People on this server. Books are shared; progress, ratings and collections are per person.</p><p><a class="btn" href="/api/admin/backup" download>Download backup</a> <em class="muted">Accounts, settings and reading data. Back up the books folder separately.</em></p></div>
    <section class="panel"><h2>Health</h2><div data-health><p class="muted">Checking…</p></div></section>
    <section class="panel"><h2>Users</h2>
      ${users.map((u) => `<div class="line"><span><b>${esc(u.username)}</b> <em class="muted">${u.role}${u.disabled ? " · disabled" : ""}${u.totp ? " · 2FA" : ""}</em><br><em class="muted">joined ${when(u.created)} · ${u.used_mb} MB used${u.quota_mb != null ? ` of ${u.quota_mb || "unlimited"}` : ""}</em></span>
        <span class="actions">
          <button class="btn" data-role="${esc(u.id)}" data-to="${u.role === "admin" ? "member" : "admin"}">${u.role === "admin" ? "Make member" : "Make admin"}</button>
          <button class="btn" data-toggle="${esc(u.id)}" data-to="${u.disabled ? "" : "1"}">${u.disabled ? "Enable" : "Disable"}</button>
          <button class="btn" data-quota="${esc(u.id)}" data-now="${u.quota_mb ?? ""}">Storage</button>
          <button class="btn" data-reset="${esc(u.id)}">Reset password</button>
          <button class="btn" data-del="${esc(u.id)}" data-name="${esc(u.username)}">Delete</button>
        </span></div>`).join("")}
    </section>
    <section class="panel"><h2>Adding books</h2><p class="muted">Who may upload to the shared library.</p>
      ${[["admins", "Admins only"], ["review", "Everyone, an admin approves each book"], ["everyone", "Everyone, straight to the library"]].map(([v, l]) => `<label class="radio"><input type="radio" name="uploads" value="${v}"${settings.uploads === v ? " checked" : ""}> ${l}</label>`).join("")}
      <label class="line">Storage per member (MB, 0 = no limit) <input type="number" min="0" name="quota" value="${settings.quota_mb}"></label>
      ${pending.length ? `<h2 class="sub">Waiting for review</h2>` + pending.map((p) => `<div class="line"><span><b>${esc(p.file)}</b><br><em class="muted">from ${esc(p.username)} · ${size(p.size)} · ${when(p.added)}</em></span><span class="actions"><button class="btn primary" data-approve="${esc(p.user)}/${enc(p.file)}">Add to library</button><button class="btn" data-reject="${esc(p.user)}/${enc(p.file)}">Turn down</button></span></div>`).join("") : ""}
    </section>
    <section class="panel"><h2>Invites</h2><p class="muted">Links work once and expire after 7 days.</p>
      ${invites.map((i) => `<div class="line"><span><code>${esc(i.url)}</code><br><em class="muted">${i.role} · expires ${when(i.expires)}</em></span><span class="actions"><button class="btn" data-copy-url="${esc(i.url)}">Copy</button><button class="btn" data-revoke="${esc(i.code)}">Revoke</button></span></div>`).join("")}
      <p><input name="invite-email" type="email" placeholder="Email it to (optional)" class="invite-email"> <button class="btn primary" data-invite="member">New invite</button> <button class="btn" data-invite="admin">New admin invite</button></p>
    </section>
    <section class="panel"><h2>Sign-in providers</h2>
      ${providers.length ? providers.map((p) => `<div class="line"><span>${esc(p.name)}<br><em class="muted">callback ${esc(p.callback)}</em></span><button class="btn" data-provider="${esc(p.id)}">${p.enabled ? "Turn off" : "Turn on"}</button></div>`).join("")
        : `<p class="muted">None set up. Add <code>OIDC_ISSUER</code>, <code>OIDC_CLIENT_ID</code>, <code>OIDC_CLIENT_SECRET</code> or <code>GITHUB_CLIENT_ID</code>, <code>GITHUB_CLIENT_SECRET</code> to the server's environment.</p>`}
    </section>
    <section class="panel"><h2>Kobo updates</h2><p class="muted">Which firmware Kobos get when they check. Turn on <b>Let kOpen choose updates</b> in WayPoint on each Kobo.</p><div data-upgrade><p class="muted">Loading…</p></div></section>
    <section class="panel"><h2>Activity</h2><p class="muted">Recent admin actions and failed sign-ins.</p>
      ${audit.length ? audit.slice(0, 30).map((a) => `<div class="line"><span><b>${esc(a.action)}</b> ${esc(a.detail)}<br><em class="muted">${esc(a.who)}</em></span><em class="muted">${ago(a.t)}</em></div>`).join("") : `<p class="muted">Nothing yet.</p>`}
    </section>`;
  send("GET", "/api/admin/health").then((h) => { const el = app.querySelector("[data-health]"); if (el) el.innerHTML = `<p>kOpen ${esc(h.version)} · up ${Math.floor(h.uptime / 3600)} h · ${h.books} books · ${h.users} people · library ${h.library_mb} MB · data ${h.data_mb} MB · mail ${h.mail ? "on" : "off"} · manga conversion ${h.kcc ? "on" : "off"}</p>${h.overdrive_capture ? `<p><b>OverDrive capture is on.</b> The Kobo's OverDrive goes through kOpen and is logged.</p>` : ""}`; }).catch(() => {});

  const act = async (fn) => { try { await fn(); admin(); } catch (e) { toast(e.message); } };
  upgradePanel();
  app.querySelector("input[name=quota]").onchange = (e) => act(() => send("PUT", "/api/admin/settings", { quota_mb: Math.max(0, parseInt(e.target.value, 10) || 0) }));
  app.querySelectorAll("[data-quota]").forEach((b) => (b.onclick = () => {
    const v = prompt("Storage for this member in MB. 0 = no limit, empty = use the default.", b.dataset.now);
    if (v === null) return;
    act(() => send("PUT", `/api/admin/users/${enc(b.dataset.quota)}`, { quota_mb: v.trim() === "" ? -1 : Math.max(0, parseInt(v, 10) || 0) }));
  }));
  app.querySelectorAll("input[name=uploads]").forEach((r) => (r.onchange = () => act(() => send("PUT", "/api/admin/settings", { uploads: r.value }))));
  app.querySelectorAll("[data-approve]").forEach((b) => (b.onclick = () => act(() => send("POST", `/api/admin/pending/${b.dataset.approve}/approve`))));
  app.querySelectorAll("[data-reject]").forEach((b) => (b.onclick = () => { if (confirm("Turn this book down? The file is deleted.")) act(() => send("DELETE", `/api/admin/pending/${b.dataset.reject}`)); }));
  app.querySelectorAll("[data-role]").forEach((b) => (b.onclick = () => act(() => send("PUT", `/api/admin/users/${enc(b.dataset.role)}`, { role: b.dataset.to }))));
  app.querySelectorAll("[data-toggle]").forEach((b) => (b.onclick = () => act(() => send("PUT", `/api/admin/users/${enc(b.dataset.toggle)}`, { disabled: Boolean(b.dataset.to) }))));
  app.querySelectorAll("[data-reset]").forEach((b) => (b.onclick = () => {
    const password = prompt("New password (10+ characters). This also turns off their 2FA:");
    if (password) act(() => send("PUT", `/api/admin/users/${enc(b.dataset.reset)}`, { password }));
  }));
  app.querySelectorAll("[data-del]").forEach((b) => (b.onclick = () => {
    if (confirm(`Delete ${b.dataset.name}? Their progress, ratings and collections go too. Books stay.`)) act(() => send("DELETE", `/api/admin/users/${enc(b.dataset.del)}`));
  }));
  app.querySelectorAll("[data-invite]").forEach((b) => (b.onclick = () => act(async () => {
    const email = app.querySelector("[name=invite-email]").value.trim();
    const { url, mailed } = await send("POST", "/api/admin/invites", { role: b.dataset.invite, email: email || null });
    if (mailed) toast(`Invite sent to ${email}`);
    else navigator.clipboard?.writeText(url).then(() => toast(email ? "Mail is off. Link copied instead" : "Invite link copied"), () => {});
  })));
  app.querySelectorAll("[data-revoke]").forEach((b) => (b.onclick = () => act(() => send("DELETE", `/api/admin/invites/${enc(b.dataset.revoke)}`))));
  app.querySelectorAll("[data-copy-url]").forEach((b) => (b.onclick = () => navigator.clipboard?.writeText(b.dataset.copyUrl).then(() => toast("Copied"))));
  app.querySelectorAll("[data-provider]").forEach((b) => (b.onclick = () => act(() => {
    const flags = Object.fromEntries(providers.map((p) => [p.id, p.id === b.dataset.provider ? !p.enabled : p.enabled]));
    return send("PUT", "/api/admin/providers", flags);
  })));
}

// add books

async function add() {
  title("Add books");
  const shared = new URL(location.href).searchParams.get("status");
  if (shared) { toast(shared.split(",").every((s) => s === "ok" || s === "queued") ? "Book received" : "Some files were not added"); history.replaceState(null, "", "/store/add"); }
  const up = await send("GET", "/api/uploads").catch(() => ({ can_upload: false, pending: [] }));
  if (!up.can_upload) {
    app.innerHTML = `<div class="page-head"><h1>Add books</h1></div><p class="muted">Only admins add books on this server.</p>`;
    return;
  }
  const waiting = up.pending.length ? `<section class="panel"><h2>Waiting for review</h2>${up.pending.map((p) => `<div class="line"><span>${esc(p.file)}</span><em class="muted">${size(p.size)}</em></div>`).join("")}</section>` : "";
  app.innerHTML = `
    <div class="page-head"><h1>Add books</h1>${up.reviewed ? `<p class="muted">An admin checks each book before it joins the library.</p>` : ""}</div>
    <label class="dropzone" data-drop>
      <input type="file" accept=".epub,.kepub,.cbz,.pdf" multiple>
      <span class="drop-icon" aria-hidden="true"><svg viewBox="0 0 48 48" width="56" height="56" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 10h12a6 6 0 0 1 4 1.6A6 6 0 0 1 28 10h12v26H28a4 4 0 0 0-4 4 4 4 0 0 0-4-4H8z"/><path d="M24 31V18m-5 5 5-5 5 5"/></svg></span>
      <b>Drop books here</b>
      <span class="muted">or <u>choose files</u> from this device</span>
      <span class="types"><i>EPUB</i><i>KEPUB</i><i>CBZ</i><i>PDF</i></span>
    </label>
    <ul class="uploads"></ul>${waiting}`;

  const zone = app.querySelector("[data-drop]");
  const input = zone.querySelector("input");
  const out = app.querySelector(".uploads");

  const upload = async (files) => {
    for (const file of files) {
      const li = document.createElement("li");
      li.className = "busy";
      li.innerHTML = `<span class="file-badge">${esc((file.name.split(".").pop() || "").slice(0, 5))}</span><span class="file-name">${esc(file.name)}<small>${size(file.size)}</small></span><em>Uploading…</em>`;
      out.prepend(li);
      const body = new FormData();
      body.append("file", file);
      try {
        const res = await fetch("/upload", { method: "POST", body });
        const page = new DOMParser().parseFromString(await res.text(), "text/html");
        const notice = page.querySelector(".notice");
        const ok = Boolean(notice?.classList.contains("ok"));
        li.className = ok ? "ok" : "bad";
        li.querySelector("em").textContent = notice ? notice.textContent.trim() : res.ok ? "Done" : "Upload failed";
      } catch {
        li.className = "bad";
        li.querySelector("em").textContent = "Upload failed";
      }
    }
    load();
  };

  input.onchange = () => { upload([...input.files]); input.value = ""; };
  ["dragenter", "dragover"].forEach((t) => zone.addEventListener(t, (e) => { e.preventDefault(); zone.classList.add("over"); }));
  ["dragleave", "drop"].forEach((t) => zone.addEventListener(t, () => zone.classList.remove("over")));
  zone.addEventListener("drop", (e) => { e.preventDefault(); if (e.dataTransfer?.files.length) upload([...e.dataTransfer.files]); });
}

// theme

function theme() { return localStorage.getItem("kopen-theme") || (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light"); }
function applyTheme() {
  document.documentElement.dataset.theme = theme();
  const b = document.querySelector("[data-toggle-theme]");
  if (b) b.textContent = theme() === "dark" ? "Light mode" : "Dark mode";
}
function toggleTheme() { localStorage.setItem("kopen-theme", theme() === "dark" ? "light" : "dark"); applyTheme(); }
applyTheme();
document.querySelector("[data-toggle-theme]").onclick = toggleTheme;

// router

const TABS = { screensavers: "screensavers", collections: "collections", collection: "collections", library: "library", search: "library", book: "library", series: "series", author: "authors", authors: "authors", stats: "stats", wishlist: "wishlist", borrow: "borrow", account: "account", admin: "admin" };

function route() {
  const url = new URL(location.href);
  const parts = url.pathname.replace(/^\/store\/?/, "").split("/").filter(Boolean).map(decodeURIComponent);
  const p = url.searchParams;
  window.scrollTo(0, 0);
  document.querySelector(".me").open = false;
  const tab = TABS[parts[0]] ?? (parts.length ? "-" : "");
  document.querySelectorAll(".tabs a, .dock a, .icons > a").forEach((a) => a.classList.toggle("on", a.dataset.tab === tab));

  if (!parts.length) return home();
  switch (parts[0]) {
    case "library": return library(p);
    case "search": return search(p);
    case "book": return parts[1] ? book(parts[1]) : missing();
    case "series": return parts[1] ? series(parts[1], p) : seriesIndex();
    case "author": return parts[1] ? author(parts[1], p) : missing();
    case "authors": return authorsIndex();
    case "collections": return collectionsIndex();
    case "collection": return parts[1] ? collection(parts[1], p) : missing();
    case "stats": return stats();
    case "wishlist": return wishlist();
    case "borrow": return borrowPage();
    case "account": return account();
    case "admin": return admin();
    case "add": return add();
    case "screensavers": return screensavers(p);
  }
  missing();
}

function go(href) {
  history.pushState(null, "", href);
  route();
}

document.addEventListener("click", (e) => {
  const a = e.target.closest("a[href^='/store']");
  if (!a || e.ctrlKey || e.metaKey || e.shiftKey || e.button) return;
  e.preventDefault();
  hideSuggest();
  go(a.getAttribute("href"));
});
window.addEventListener("popstate", route);

// search box

const form = document.querySelector(".search");
const input = form.querySelector("input");
const box = form.querySelector(".suggest");
let pick = -1;

function hideSuggest() { box.hidden = true; pick = -1; }

input.addEventListener("input", () => {
  const q = input.value.trim();
  const hits = q.length < 2 ? [] : books.filter((b) => matches(b, q)).slice(0, 6);
  pick = -1;
  box.innerHTML = hits.map((b) => `<li><a href="/store/book/${enc(b.id)}"><img src="${cover(b.id, 68, 100)}" alt=""><span>${esc(b.title)}<small>${esc(b.author)}${b.series ? " · " + esc(b.series.name) : ""}</small></span></a></li>`).join("");
  box.hidden = !hits.length;
});

input.addEventListener("keydown", (e) => {
  const items = [...box.querySelectorAll("a")];
  if (box.hidden || !items.length) return;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    pick = (pick + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length;
    items.forEach((a, i) => a.classList.toggle("on", i === pick));
  } else if (e.key === "Enter" && pick >= 0) {
    e.preventDefault();
    items[pick].click();
  } else if (e.key === "Escape") hideSuggest();
});

document.addEventListener("click", (e) => { if (!form.contains(e.target)) hideSuggest(); });

form.addEventListener("submit", (e) => {
  e.preventDefault();
  hideSuggest();
  const q = input.value.trim();
  go(q ? `/store/search?q=${enc(q)}` : "/store/library");
});

// start

function load(first) {
  return fetch("/api/books", { cache: "no-store" })
    .then((r) => {
      if (r.status === 401) { location.href = "/"; throw new Error("signed out"); }
      return r.json();
    })
    .then((data) => { books = data; return fetch("/api/collections", { cache: "no-store" }).then((r) => (r.ok ? r.json() : [])); })
    .then((data) => { shelves = data || []; if (first) route(); })
    .catch(() => { if (first) app.innerHTML = `<p class="empty">Could not load your library.</p>`; });
}
load(true);

// Covers that fail to load fall back to the title block.
document.addEventListener("error", (e) => {
  const img = e.target;
  if (img.tagName !== "IMG") return;
  if (img.closest(".cover")) img.remove();
  else img.hidden = true;
}, true);

// collections

async function api(method, url, body) {
  const res = await fetch(url, { method, headers: body ? { "content-type": "application/json" } : {}, body: body ? JSON.stringify(body) : undefined });
  if (!res.ok) throw new Error(res.status);
  return res.status === 204 ? null : res.json();
}

const shelfById = (id) => shelves.find((s) => s.id === id);
const inShelf = (s) => s.items.map(byId).filter(Boolean);

function collectionsIndex() {
  title("Collections");
  app.innerHTML = `
    <div class="page-head"><h1>Collections</h1></div>
    <form class="new-collection"><input name="name" placeholder="New collection name" maxlength="100" required><button class="btn primary">Create</button></form>
    ${shelves.length ? `<ul class="tiles">${shelves.map((s) => {
      const list = inShelf(s);
      return `<li><a class="tile" href="/store/collection/${enc(s.id)}"><div class="fan">${list.slice(0, 3).map((b) => coverBox(b, 120, 180)).join("") || `<div class="cover"></div>`}</div><div><b>${esc(s.name)}</b><span>${plural(list.length, "book")}</span></div></a></li>`;
    }).join("")}</ul>` : `<p class="empty">No collections yet. Make one here or on your Kobo, it syncs both ways.</p>`}`;

  app.querySelector(".new-collection").onsubmit = async (e) => {
    e.preventDefault();
    try {
      const s = await api("POST", "/api/collections", { name: new FormData(e.target).get("name") });
      shelves.push(s);
      go(`/store/collection/${enc(s.id)}`);
    } catch { toast("Could not create"); }
  };
}

function collection(id, params) {
  const s = shelfById(id);
  if (!s) return missing();
  title(s.name);
  list(s.name, inShelf(s), params, `/store/collection/${enc(id)}`, back("/store/collections", "← All collections"));
  app.querySelector(".page-head").insertAdjacentHTML("beforeend", `<div class="hero-actions"><button class="btn" data-rename>Rename</button><button class="btn" data-delete>Delete</button></div>`);
  app.querySelector("[data-rename]").onclick = async () => {
    const name = prompt("Collection name", s.name);
    if (!name?.trim()) return;
    try { await api("PUT", `/api/collections/${enc(id)}`, { name }); s.name = name.trim(); route(); } catch { toast("Could not rename"); }
  };
  app.querySelector("[data-delete]").onclick = async () => {
    if (!confirm(`Delete "${s.name}"? The books stay in your library.`)) return;
    try { await api("DELETE", `/api/collections/${enc(id)}`); shelves = shelves.filter((x) => x !== s); go("/store/collections"); } catch { toast("Could not delete"); }
  };
}

function collectionBox(b) {
  const el = app.querySelector("[data-collections]");
  if (!shelves.length) {
    el.innerHTML = `<p class="muted">No collections yet. <a href="/store/collections">Make one</a>.</p>`;
    return;
  }
  el.innerHTML = shelves.map((s) => `<button type="button" class="chip${s.items.includes(b.id) ? " on" : ""}" data-shelf="${esc(s.id)}">${esc(s.name)}</button>`).join(" ");
  el.querySelectorAll("[data-shelf]").forEach((btn) => (btn.onclick = async () => {
    const s = shelfById(btn.dataset.shelf);
    const items = s.items.includes(b.id) ? s.items.filter((i) => i !== b.id) : [...s.items, b.id];
    try { await api("PUT", `/api/collections/${enc(s.id)}`, { items }); s.items = items; collectionBox(b); } catch { toast("Could not update"); }
  }));
}

if (document.body.dataset.admin) document.querySelectorAll("[data-admin-only]").forEach((el) => (el.hidden = false));
send("GET", "/api/uploads").then((u) => { if (!u.can_upload) document.querySelector(".btn.add").hidden = true; }).catch(() => {});

function showCodes(box, codes, me) {
  box.innerHTML = `
    <p><b>Save these recovery codes.</b> Each one signs you in once if you lose your phone. They won't be shown again.</p>
    <ol class="codes">${codes.map((c) => `<li><code>${esc(c)}</code></li>`).join("")}</ol>
    <div class="hero-actions"><button class="btn" data-copy-codes>Copy</button><button class="btn primary" data-done>I saved them</button></div>`;
  box.querySelector("[data-copy-codes]").onclick = () => navigator.clipboard?.writeText(codes.join("\n")).then(() => toast("Copied"));
  box.querySelector("[data-done]").onclick = () => totpBox(me);
}
send("GET", "/api/me/notices").then((n) => { if (n.some((x) => !x.read)) document.querySelector(".me").classList.add("dot"); }).catch(() => {});

// edit a book

function editBox(b) {
  const el = app.querySelector("[data-editbox]");
  el.innerHTML = `
    <form class="edit">
      <label>Title <input name="title" value="${esc(b.title)}" required></label>
      <label>Author <input name="author" value="${esc(b.author)}" required></label>
      <label>Series <input name="series" value="${esc(b.series?.name ?? "")}"></label>
      <label>Number in series <input name="number" type="number" step="0.1" min="0" value="${esc(b.series?.number ?? "")}"></label>
      <label>Description <textarea name="description" rows="5">${esc(strip(b.description))}</textarea></label>
      <label class="radio"><input type="checkbox" name="private"${b.private ? " checked" : ""}> Only I can see this book</label>
      <div class="actions"><button class="btn primary">Save</button><button class="btn" type="button" data-lookup>Find on Open Library</button><button class="btn" type="button" data-delete>Remove from library</button></div>
    </form>
    <div data-found></div>`;
  const form = el.querySelector("form");
  form.onsubmit = async (e) => {
    e.preventDefault();
    const f = new FormData(form);
    const body = { title: f.get("title"), author: f.get("author"), series: f.get("series"), description: f.get("description"), private: f.get("private") === "on" };
    if (f.get("number") !== "") body.number = Number(f.get("number"));
    try { await send("PUT", `/api/books/${enc(b.id)}`, body); toast("Saved"); await load(); book(b.id); }
    catch (err) { toast(err.message || "Could not save"); }
  };
  el.querySelector("[data-delete]").onclick = async () => {
    if (!confirm(`Remove "${b.title}" from the library? It goes to the trash folder on the server.`)) return;
    try { await send("DELETE", `/api/books/${enc(b.id)}`); toast("Removed"); await load(); go("/store/library"); }
    catch (err) { toast(err.message || "Could not remove"); }
  };
  el.querySelector("[data-lookup]").onclick = async () => {
    const out = el.querySelector("[data-found]");
    out.innerHTML = `<p class="muted">Searching…</p>`;
    let list;
    const q = `${form.elements.title.value} ${form.elements.author.value}`;
    try { list = await send("GET", `/api/books/${enc(b.id)}/lookup?q=${enc(q)}`); }
    catch { out.innerHTML = `<p class="muted">Open Library did not answer.</p>`; return; }
    if (!list.length) { out.innerHTML = `<p class="muted">Nothing found.</p>`; return; }
    out.innerHTML = list.map((c, i) => `<div class="line found">${c.cover ? `<img src="${esc(c.cover.replace("-L.", "-S."))}" alt="">` : ""}<span><b>${esc(c.title)}</b><br><em class="muted">${esc(c.author ?? "")}${c.year ? " · " + esc(c.year) : ""}${c.series ? " · " + esc(c.series) : ""}</em></span><span class="actions"><button class="btn" data-use="${i}">Use details</button>${c.cover_id ? `<button class="btn" data-cover="${c.cover_id}">Use cover</button>` : ""}</span></div>`).join("");
    out.querySelectorAll("[data-use]").forEach((btn) => (btn.onclick = () => {
      const c = list[btn.dataset.use];
      form.elements.title.value = c.title || form.elements.title.value;
      form.elements.author.value = c.author || form.elements.author.value;
      if (c.series) form.elements.series.value = String(c.series).replace(/\s*[;#].*$/, "");
      toast("Filled in. Check and save.");
    }));
    out.querySelectorAll("[data-cover]").forEach((btn) => (btn.onclick = async () => {
      try { await send("POST", `/api/books/${enc(b.id)}/cover`, { cover_id: Number(btn.dataset.cover) }); toast("Cover changed"); await load(); book(b.id); }
      catch (err) { toast(err.message || "Could not get that cover"); }
    }));
  };
}

// wishlist

async function wishlist() {
  title("Wishlist");
  const admin = !document.querySelector("[data-admin-only]")?.hidden;
  const { scope } = await send("GET", "/api/wishlist-settings").catch(() => ({ scope: "all" }));
  const open = scope !== "store";
  app.innerHTML = `<div class="page-head"><h1>Wishlist</h1><p class="muted">Books you'd like to read. Admins see every wish and can add the book to the library.</p></div>
    ${admin ? `<section class="panel wish-scope"><h2>What people can wish for</h2><label class="radio"><input type="radio" name="scope" value="all"${open ? " checked" : ""}> Any book (searches Open Library, even books not on this server)</label><label class="radio"><input type="radio" name="scope" value="store"${open ? "" : " checked"}> Only books in this store</label></section>` : ""}
    <section class="panel"><form class="wish-find"><input name="q" placeholder="${open ? "Search Open Library by title or author" : "Search books in this store"}" autocomplete="off"><button class="btn primary">Search</button></form><div data-found></div></section>
    <section class="panel"><h2>Wished for</h2><div data-wishes><p class="muted">Loading…</p></div></section>`;
  app.querySelectorAll("[name=scope]").forEach((r) => (r.onchange = async () => {
    try { await send("PUT", "/api/wishlist-settings", { scope: r.value }); toast("Saved"); wishlist(); } catch (err) { toast(err.message || "Could not save"); }
  }));
  const wishes = app.querySelector("[data-wishes]");
  const ol = (id) => `https://covers.openlibrary.org/b/id/${id}-S.jpg`;
  const draw = async () => {
    let list;
    try { list = await send("GET", "/api/wishlist"); } catch { wishes.innerHTML = `<p class="muted">Could not load.</p>`; return; }
    if (!list.length) { wishes.innerHTML = `<p class="muted">Nothing yet. Search above to add a book.</p>`; return; }
    wishes.innerHTML = list.map((w) => `<div class="line found">${w.cover_id ? `<img src="${ol(w.cover_id)}" alt="">` : ""}<span><b>${esc(w.title)}</b><br><em class="muted">${esc(w.author)}${w.username && !w.mine ? " · " + t("wished by") + " " + esc(w.username) : ""} · ${when(w.added)}</em></span><span class="actions">${admin ? `<button class="btn" data-done="${esc(w.id)}">Added to library</button>` : ""}<button class="btn" data-drop="${esc(w.id)}">Remove</button></span></div>`).join("");
    wishes.querySelectorAll("[data-drop]").forEach((b) => (b.onclick = async () => { await send("DELETE", `/api/wishlist/${enc(b.dataset.drop)}`).catch(() => {}); draw(); }));
    wishes.querySelectorAll("[data-done]").forEach((b) => (b.onclick = async () => { await send("POST", `/api/wishlist/${enc(b.dataset.done)}/added`).catch(() => {}); toast("They'll get a notice"); draw(); }));
  };
  const form = app.querySelector(".wish-find");
  const found = app.querySelector("[data-found]");
  form.onsubmit = async (e) => {
    e.preventDefault();
    const q = form.elements.q.value.trim();
    if (q.length < 2) return;
    found.innerHTML = `<p class="muted">Searching…</p>`;
    let list;
    if (open) { try { list = await send("GET", `/api/openlibrary?q=${enc(q)}`); } catch { found.innerHTML = `<p class="muted">Open Library did not answer.</p>`; return; } }
    else { const ql = q.toLowerCase(); list = books.filter((b) => (b.title + " " + (b.author || "")).toLowerCase().includes(ql)).slice(0, 30).map((b) => ({ title: b.title, author: b.author || "" })); }
    const have = (c) => open && books.some((b) => b.title.toLowerCase() === String(c.title).toLowerCase());
    found.innerHTML = list.length ? list.map((c, i) => `<div class="line found">${c.cover_id ? `<img src="${ol(c.cover_id)}" alt="">` : ""}<span><b>${esc(c.title)}</b><br><em class="muted">${esc(c.author ?? "")}${c.year ? " · " + esc(c.year) : ""}</em></span><span class="actions">${have(c) ? `<em class="muted">In the library</em>` : `<button class="btn" data-wish="${i}">Add to wishlist</button>`}</span></div>`).join("") : `<p class="muted">Nothing found.</p>`;
    found.querySelectorAll("[data-wish]").forEach((b) => (b.onclick = async () => {
      const c = list[b.dataset.wish];
      try { await send("POST", "/api/wishlist", { title: c.title, author: c.author ?? "", cover_id: c.cover_id ?? null }); toast("On your wishlist"); b.replaceWith(Object.assign(document.createElement("em"), { className: "muted", textContent: "Wished" })); draw(); }
      catch (err) { toast(err.message || "Could not add"); }
    }));
  };
  draw();
}

﻿// openDrive: libraries, cards, loans, holds

const KINDS = { kopen: "On this server", overdrive: "OverDrive / Libby", opds: "OPDS catalog", archive: "Internet Archive", web: "Website" };
const PRESETS = [
  { name: "Project Gutenberg", kind: "opds", url: "https://www.gutenberg.org/ebooks.opds/", note: "70,000 free classics" },
  { name: "Internet Archive", kind: "archive", url: "https://archive.org", note: "Public-domain books" },
  { name: "Home library", kind: "kopen", url: "", note: "Lend your own books" },
];
const hue = (s) => [...String(s)].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7);
const tile = (name) => `<span class="lib-tile" data-h="${hue(name)}">${esc(String(name).trim().charAt(0).toUpperCase() || "?")}</span>`;
const fakeCover = (t, author = "") => `<span class="gen-cover" data-h="${hue(t)}"><b>${esc(t)}</b>${author ? `<i>${esc(author)}</i>` : ""}</span>`;
const realCover = (src, t, author) => fakeCover(t, author) + (src && !src.startsWith("data:") ? `<img src="${esc(src)}" alt="" loading="lazy" referrerpolicy="no-referrer">` : "");
// Broken remote covers fall back to the made-up cover behind them.
document.addEventListener("error", (e) => { if (e.target.tagName === "IMG" && e.target.closest(".cat-cover")) e.target.remove(); }, true);
// The page policy blocks style="" attributes, so colors and widths are set here.
new MutationObserver(() => {
  app.querySelectorAll("[data-h]").forEach((el) => { el.style.setProperty("--h", el.dataset.h); el.removeAttribute("data-h"); });
  app.querySelectorAll("[data-w]").forEach((el) => { el.style.width = el.dataset.w + "%"; el.removeAttribute("data-w"); });
}).observe(app, { childList: true, subtree: true });
const daysLeft = (t) => Math.max(0, Math.ceil((t - Date.now() / 1000) / 86400));
const ADD_MSG = { ok: "Added. Sync your Kobo.", converted: "Added. Sync your Kobo.", queued: "Sent for review", quota: "Not enough space left", forbidden: "You can't add books" };

async function borrowPage() {
  await finishLibrarySignIn();
  title("openDrive");
  app.innerHTML = `<div class="od-hero"><div><h1>openDrive</h1><p>Borrow from your libraries. Loans land on your Kobo and go back on their own when due.</p></div><div class="od-stats" data-stats></div></div>
    <div data-lend><p class="muted">Loading…</p></div>`;
  const box = app.querySelector("[data-lend]");
  const stats = app.querySelector("[data-stats]");
  const draw = async () => {
    let d;
    try { d = await send("GET", "/api/lending"); } catch { box.innerHTML = `<p class="muted">Could not load openDrive.</p>`; return; }
    const carded = new Set(d.cards.map((c) => c.library));
    const loose = d.libraries.filter((l) => !carded.has(l.id));
    stats.innerHTML = [["Loans", d.loans.length + (d.remote || []).length], ["Holds", d.holds.length], ["Cards", d.cards.length]].map(([k, v]) => `<div><b>${v}</b><span>${k}</span></div>`).join("");

    const loans = d.loans.map((l) => {
      const left = daysLeft(l.due);
      const total = Math.max(1, Math.round((l.due - l.since) / 86400)) || 21;
      return `<article class="loan">
        <a href="/store/book/${enc(l.book.id)}" class="loan-cover"><img src="${cover(l.book.id, 200, 300)}" alt="" loading="lazy"></a>
        <div class="loan-body"><a href="/store/book/${enc(l.book.id)}"><b>${esc(l.book.title)}</b></a><em>${esc(l.book.author)}</em>
          <span class="due ${left <= 3 ? "soon" : ""}">${left ? `${left} day${left === 1 ? "" : "s"} left` : "Due today"}</span>
          <span class="due-bar"><i data-w="${Math.min(100, Math.round((left / total) * 100))}"></i></span>
          <small class="muted">${esc(l.library)} · due ${when(l.due)}</small>
          <span class="actions">${l.renewable ? `<button class="btn" data-renew="${esc(l.id)}">Renew</button>` : ""}<button class="btn" data-return="${esc(l.id)}">Return</button></span></div></article>`;
    }).join("");

    const holds = d.holds.map((h) => `<div class="hold"><img src="${cover(h.book.id, 80, 120)}" alt="" loading="lazy"><span><b>${esc(h.book.title)}</b><em class="muted">${esc(h.library)}</em></span><span class="place">#${h.place}<small>in line</small></span><button class="btn" data-cancel="${esc(h.id)}">Cancel</button></div>`).join("");

    const cards = d.cards.map((c) => `<article class="lib-card">
        ${tile(c.name)}<div><b>${esc(c.name)}</b><em>${esc(KINDS[c.kind] ?? c.kind)}${c.label ? ` · ${esc(c.label)}` : ""}</em></div>
        <span class="actions">${c.kind === "web" ? "" : `<button class="btn primary" data-browse="${esc(c.id)}">${c.kind === "overdrive" ? "Search" : "Browse"}</button>`}${c.url ? `<a class="btn" href="${esc(c.url)}" target="_blank" rel="noopener">Site</a>` : ""}<button class="btn icon" title="Remove card" aria-label="Remove card" data-uncard="${esc(c.id)}">×</button></span></article>`).join("");

    const addCards = loose.length ? `<div class="lib-add"><h3>Add a card</h3><div class="chips">${loose.map((l) => `<button class="chip-btn" data-addcard="${esc(l.id)}">${tile(l.name)}<span>${esc(l.name)}</span><b>+</b></button>`).join("")}</div></div>` : "";

    box.innerHTML = `
      ${d.loans.length ? `<section class="od-sec"><h2>On loan</h2><div class="loans">${loans}</div></section>` : ""}
      ${(d.remote || []).length ? `<section class="od-sec"><h2>${esc(t("From your libraries"))}</h2>${d.remote.map((l) => `<div class="line">${tile(l.title)}<span><b>${esc(l.title)}</b><br><em class="muted">${esc(l.library)}${l.due ? ` · ${esc(t("due"))} ${when(l.due)}` : ""}</em></span><span class="actions"><button class="btn" data-rreturn="${esc(l.id)}">${esc(t("Return"))}</button></span></div>`).join("")}</section>` : ""}
      ${d.holds.length ? `<section class="od-sec"><h2>Holds</h2><div class="holds">${holds}</div></section>` : ""}
      <section class="od-sec"><h2>Your libraries</h2>
        ${d.cards.length ? `<div class="lib-grid">${cards}</div>` : d.libraries.length ? `<p class="empty-note">Pick a library below to add your card.</p>` : `<div class="empty-note"><b>No libraries yet.</b> ${d.admin ? "Add one below in a tap." : "Ask your admin to set one up."}</div>`}
        ${addCards}
      </section>
      ${d.cards.some((c) => c.kind === "opds") ? `<section class="od-sec" data-adobe></section>` : ""}
      <div data-catalog></div>
      ${d.admin ? adminLending(d) : ""}`;
    wireAdobe(box.querySelector("[data-adobe]"), d.cards.filter((c) => c.kind === "opds"));

    const on = (sel, fn) => box.querySelectorAll(sel).forEach((b) => (b.onclick = async (e) => { e.preventDefault(); b.disabled = true; try { await fn(b); } catch (err) { toast(err.message || "Failed"); } draw(); }));
    on("[data-renew]", async (b) => { const r = await send("POST", `/api/lending/loans/${enc(b.dataset.renew)}/renew`); toast(`Renewed. Due ${when(r.due)}`); });
    on("[data-rreturn]", async (b) => { if (confirm(t("Return this book to the library?"))) { await send("POST", `/api/lending/remote/${enc(b.dataset.rreturn)}/return`); toast(t("Returned")); } });
    on("[data-return]", async (b) => { if (confirm("Return this book?")) { await send("POST", `/api/lending/loans/${enc(b.dataset.return)}/return`); toast("Returned"); } });
    on("[data-cancel]", async (b) => { await send("DELETE", `/api/lending/holds/${enc(b.dataset.cancel)}`); toast("Hold cancelled"); });
    on("[data-uncard]", async (b) => { if (confirm("Remove this card?")) await send("DELETE", `/api/lending/cards/${enc(b.dataset.uncard)}`); });
    on("[data-addcard]", async (b) => { await send("POST", "/api/lending/cards", { library: b.dataset.addcard, label: "" }); toast("Card added"); });
    on("[data-unlib]", async (b) => { if (confirm("Remove this library, its cards, loans and holds?")) await send("DELETE", `/api/lending/libraries/${enc(b.dataset.unlib)}`); });
    on("[data-preset]", async (b) => { const p = PRESETS[b.dataset.preset]; await send("POST", "/api/lending/libraries", { name: p.name, kind: p.kind, url: p.url, loan_days: 21, max_loans: 5, max_holds: 5, overdrive_id: "" }); toast(`${p.name} added`); });
    const submit = (sel, fn, stay) => { const f = box.querySelector(sel); if (f) f.onsubmit = async (e) => { e.preventDefault(); try { await fn(f.elements); if (!stay) draw(); } catch (err) { toast(err.message || "Failed"); } }; };
    submit("[data-lib]", async (f) => { await send("POST", "/api/lending/libraries", { name: f.name.value, kind: f.kind.value, url: f.url.value, loan_days: +f.loan_days.value, max_loans: +f.max_loans.value, max_holds: +f.max_holds.value, overdrive_id: f.overdrive_id.value }); toast("Library added"); });
    submit("[data-odfind]", async (f) => {
      const out = box.querySelector("[data-odfound]");
      out.innerHTML = `<p class="muted">${esc(t("Searching…"))}</p>`;
      const list = await send("GET", `/api/lending/overdrive/find?q=${enc(f.q.value)}`);
      const have = new Set(d.libraries.map((l) => l.url));
      out.innerHTML = list.length ? list.map((l, i) => `<div class="line">${tile(l.name)}<span><b>${esc(l.name)}</b><br><em class="muted">${esc(l.place)} · ${esc(l.url)}</em></span><span class="actions">${have.has(l.url) ? `<em class="muted">${esc(t("Added"))}</em>` : `<button class="btn" data-odadd="${i}">${esc(t("Add"))}</button>`}</span></div>`).join("") : `<p class="muted">${esc(t("No OverDrive library found."))}</p>`;
      out.querySelectorAll("[data-odadd]").forEach((b) => (b.onclick = async () => {
        const l = list[b.dataset.odadd];
        try { await send("POST", "/api/lending/libraries", { name: l.name, kind: "overdrive", url: l.url, loan_days: 21, max_loans: 5, max_holds: 5, overdrive_id: l.website_id }); toast(`${l.name} ${t("added")}`); draw(); } catch (err) { toast(err.message || "Failed"); }
      }));
    }, true);
    submit("[data-copies]", async (f) => { await send("POST", "/api/lending/copies", { book: f.book.value, library: f.library.value, copies: +f.copies.value }); toast("Saved"); });
    const libForm = box.querySelector("[data-lib]");
    if (libForm) { const sync = () => (libForm.dataset.kind = libForm.elements.kind.value); libForm.elements.kind.onchange = sync; sync(); }
    box.querySelectorAll("[data-browse]").forEach((b) => (b.onclick = () => openCard(d.cards.find((c) => c.id === b.dataset.browse), draw)));
    if (d.admin) staffView(box.querySelector("[data-staff]"));
  };
  draw();
}

function adminLending(d) {
  const have = new Set(d.libraries.map((l) => l.name));
  const presets = PRESETS.map((p, i) => have.has(p.name) ? "" : `<button class="preset" data-preset="${i}">${tile(p.name)}<span><b>${esc(p.name)}</b><em>${esc(p.note)}</em></span><b class="plus">+</b></button>`).join("");
  const lendable = d.libraries.filter((l) => l.kind === "kopen");
  return `<details class="od-admin"${d.libraries.length ? "" : " open"}><summary><h2>Manage libraries</h2><span class="muted">Admin</span></summary>
    ${presets ? `<h3>Quick add</h3><div class="presets">${presets}</div>` : ""}
    <h3>Find an OverDrive library</h3><p class="muted">Every library on OverDrive and Libby. Search by city or library name.</p>
    <form class="od-form" data-odfind><label>Library or city<input name="q" required minlength="2" placeholder="Toronto"></label><button class="btn">Search</button></form>
    <div data-odfound></div>
    ${d.libraries.length ? `<h3>Libraries</h3>${d.libraries.map((l) => `<div class="line">${tile(l.name)}<span><b>${esc(l.name)}</b><br><em class="muted">${esc(KINDS[l.kind])}${l.kind === "kopen" ? ` · ${l.loan_days} days · ${l.max_loans} loans · ${l.max_holds} holds` : ` · ${esc(l.url)}`}</em></span><span class="actions"><button class="btn" data-unlib="${esc(l.id)}">Remove</button></span></div>`).join("")}` : ""}
    <h3>Add a library</h3>
    <form class="od-form" data-lib>
      <label>Name<input name="name" required maxlength="120" placeholder="My city library"></label>
      <label>Type<select name="kind">${Object.entries(KINDS).map(([k, v]) => `<option value="${k}">${v}</option>`).join("")}</select></label>
      <label class="for-remote">Address<input name="url" placeholder="https://…"></label>
      <label class="for-overdrive">OverDrive id<input name="overdrive_id" placeholder="optional"></label>
      <label class="for-kopen">Loan days<input name="loan_days" type="number" min="1" max="120" value="21"></label>
      <label class="for-kopen">Loans per card<input name="max_loans" type="number" min="1" value="5"></label>
      <label class="for-kopen">Holds per card<input name="max_holds" type="number" min="0" value="5"></label>
      <button class="btn primary">Add library</button>
    </form>
    ${lendable.length ? `<h3>Lend a book</h3><form class="od-form" data-copies>
      <label class="wide">Book<select name="book">${books.filter((b) => !b.drm).map((b) => `<option value="${esc(b.id)}">${esc(b.title)}</option>`).join("")}</select></label>
      <label>Library<select name="library">${lendable.map((l) => `<option value="${esc(l.id)}">${esc(l.name)}</option>`).join("")}</select></label>
      <label>Copies<input name="copies" type="number" min="0" value="1"></label>
      <button class="btn primary">Set copies</button></form>
      <p class="muted small">Lent books leave everyone's shelf and come back as loans. 0 copies stops lending.</p>` : ""}
    <div data-staff></div></details>`;
}

function shelfPanel(card, body) {
  const shelf = app.querySelector("[data-catalog]");
  shelf.innerHTML = `<section class="od-sec catalog"><div class="cat-head">${tile(card.name)}<h2>${esc(card.name)}</h2><button class="btn icon" data-close title="Close" aria-label="Close">×</button></div><div data-body>${body}</div></section>`;
  shelf.querySelector("[data-close]").onclick = () => (shelf.innerHTML = "");
  return shelf.querySelector(".catalog");
}

const bookTile = (cov, t, author, meta, actions) => `<article class="cat-book"><div class="cat-cover">${cov}</div><b>${esc(t)}</b>${author ? `<em>${esc(author)}</em>` : ""}${meta ? `<small>${meta}</small>` : ""}<span class="actions">${actions}</span></article>`;

async function browse(card, redraw) {
  const panel = shelfPanel(card, `<p class="muted">Loading…</p>`);
  const body = panel.querySelector("[data-body]");
  panel.scrollIntoView({ behavior: "smooth" });
  let list;
  try { list = await send("GET", `/api/lending/catalog?library=${enc(card.library)}`); } catch (err) { body.innerHTML = `<p class="empty-note">${esc(err.message || "Could not load.")}</p>`; return; }
  body.innerHTML = list.length ? `<div class="cat-grid">${list.map((b) => bookTile(`<img src="${cover(b.id, 200, 300)}" alt="" loading="lazy">`, b.title, b.author, `${b.available} of ${b.copies} free${b.waiting ? ` · ${b.waiting} waiting` : ""}`, `<button class="btn primary" data-get="${esc(b.id)}">${b.available && !b.waiting ? "Borrow" : "Place hold"}</button>`)).join("")}</div>` : `<p class="empty-note">Nothing to lend yet.</p>`;
  body.querySelectorAll("[data-get]").forEach((b) => (b.onclick = async () => {
    b.disabled = true;
    try {
      const r = await send("POST", "/api/lending/borrow", { book: b.dataset.get, card: card.id });
      toast(r.status === "loan" ? `Borrowed. Due ${when(r.due)}. Sync your Kobo.` : `On hold, #${r.place} in line`);
      await redraw();
    } catch (err) { toast(err.message || "Failed"); b.disabled = false; }
  }));
}

// A catalog behind a login: the card number and PIN stay on this server and
// are never shown again.
function cardLogin(card) {
  if (card.kind !== "opds") return "";
  if (card.signed_in) return `<p class="muted card-login">${esc(t("Signed in with your card."))} <button class="link" data-logout>${esc(t("Sign out"))}</button></p>`;
  return `<div class="card-login" data-login><p class="muted">${esc(t("Checking how this library signs you in…"))}</p></div>`;
}

// Libraries sign people in two ways: card number and PIN here, or their own
// sign-in page (OAuth). That page hands back a token, either straight to
// this page or as an address the person pastes in.
async function wireLogin(root, card, again) {
  const out = root.querySelector("[data-logout]");
  if (out) out.onclick = async () => { await send("DELETE", `/api/lending/cards/${enc(card.id)}/login`); card.signed_in = false; again(); };
  const box = root.querySelector("[data-login]");
  if (!box) return;
  const save = async (body) => {
    try { await send("PUT", `/api/lending/cards/${enc(card.id)}/login`, body); card.signed_in = true; toast(t("Signed in")); again(); }
    catch (err) { toast(err.message || "Failed"); }
  };
  let how = { kind: "basic" };
  try { how = await send("GET", `/api/lending/cards/${enc(card.id)}/signin`); } catch {}
  box.innerHTML = `<form class="od-form" data-basic><label>${esc(t("Card number"))}<input name="card" required autocomplete="username"></label>
    <label>${esc(t("PIN or password"))}<input name="pin" type="password" required autocomplete="current-password"></label>
    <button class="btn">${esc(t("Sign in"))}</button></form>`;
  const f = box.querySelector("[data-basic]");
  f.onsubmit = (e) => { e.preventDefault(); save({ card: f.elements.card.value, pin: f.elements.pin.value }); };
  if (how.kind === "oauth") {
    // Fallback when the library's page needs more than a card and PIN.
    const back = `${location.origin}${location.pathname}?card=${enc(card.id)}`;
    const go = `${how.url}${how.url.includes("?") ? "&" : "?"}redirect_uri=${enc(back)}&state=${enc(card.id)}`;
    box.insertAdjacentHTML("beforeend", `<details><summary>${esc(t("Sign in at the library instead"))}</summary>
      <a class="btn" href="${esc(go)}" target="_blank" rel="noopener">${esc(t("Open the library's sign-in page"))}</a>
      <form class="od-form" data-paste><label>${esc(t("If the library ends on an address starting with opds://, paste it here"))}<input name="token" required autocomplete="off"></label><button class="btn">${esc(t("Save"))}</button></form></details>`);
    const p = box.querySelector("[data-paste]");
    p.onsubmit = (e) => { e.preventDefault(); save({ token: p.elements.token.value }); };
  }
}

// Library books for a Kobo come locked to an Adobe ID (now ByteBooks ID):
// kOpen signs in to it once to download them.
async function wireAdobe(sec, cards = []) {
  if (!sec) return;
  let s = { ready: false };
  try { s = await send("GET", "/api/lending/adobe"); } catch {}
  const head = `<h2>${esc(t("Adobe ID"))}</h2>`;
  if (s.ready) {
    sec.innerHTML = `${head}<p class="muted">${esc(t("Library books download for"))} <b>${esc(s.id || "")}</b>. ${esc(s.source === "kobo" ? t("kOpen uses the authorization your Kobo already has, so it opens them as they are.") : t("Authorize your Kobo with the same ID in Adobe Digital Editions to open them."))} <button class="link" data-adobeout>${esc(t("Remove"))}</button></p>`;
    sec.innerHTML += cards.map((c) => `<p><button class="btn" data-adobesync="${esc(c.id)}">${esc(t("Bring my current loans"))}: ${esc(c.name || "")}</button></p>`).join("");
    sec.querySelector("[data-adobeout]").onclick = async () => { if (confirm(t("Stop downloading library books for this Adobe ID?"))) { await send("DELETE", "/api/lending/adobe"); wireAdobe(sec, cards); } };
    sec.querySelectorAll("[data-adobesync]").forEach((b) => b.onclick = async () => {
      b.disabled = true; b.textContent = t("Working…");
      try {
        const r = await send("POST", `/api/lending/cards/${encodeURIComponent(b.dataset.adobesync)}/adobe-sync`);
        toast(r.added.length ? `${t("Sent to your Kobo")}: ${r.added.join(", ")}` : r.failed.length ? r.failed[0].error : t("Nothing new to bring"));
      } catch (e) { toast(e.message || String(e)); }
      wireAdobe(sec, cards);
    });
    return;
  }
  sec.innerHTML = `${head}<p class="muted">${esc(t("Your Kobo opens library books locked to an Adobe ID (now called ByteBooks ID). Sign in once so kOpen can download them."))}</p>
    <form class="od-form" data-adobein><label>${esc(t("Email"))}<input name="username" type="email" required autocomplete="username"></label>
    <label>${esc(t("Password"))}<input name="password" type="password" required autocomplete="current-password"></label>
    <button class="btn primary">${esc(t("Sign in"))}</button></form>`;
  sec.insertAdjacentHTML("beforeend", `<details data-kobodrm><summary>${esc(t("Use the authorization my Kobo already has"))}</summary>
    <p class="muted">${esc(t("If your Kobo is already authorized with your Adobe ID, kOpen can use that instead of signing in again. Plug it in and pick these three files from the reader:"))}</p>
    <form class="od-form" data-kobodrmform><label>.adobe-digital-editions/activation.xml<input name="activation" type="file" required></label>
    <label>.adobe-digital-editions/device.xml<input name="device" type="file" required></label>
    <label>.kobo/device.salt.conf<input name="salt" type="file" required></label>
    <button class="btn">${esc(t("Use it"))}</button></form></details>`);
  const k = sec.querySelector("[data-kobodrmform]");
  k.onsubmit = async (e) => {
    e.preventDefault();
    const b = k.querySelector("button"); b.disabled = true; b.textContent = t("Working…");
    const body = new FormData();
    for (const name of ["activation", "device", "salt"]) body.append(name, k.elements[name].files[0]);
    try {
      const r = await fetch("/api/lending/adobe/kobo", { method: "PUT", body, credentials: "same-origin" });
      if (!r.ok) throw new Error((await r.text()) || t("Failed"));
      toast(t("kOpen now uses your Kobo\u2019s authorization")); wireAdobe(sec, cards);
    } catch (err) { toast(err.message || "Failed"); b.disabled = false; b.textContent = t("Use it"); }
  };
  const f = sec.querySelector("[data-adobein]");
  f.onsubmit = async (e) => {
    e.preventDefault();
    const b = f.querySelector("button"); b.disabled = true; b.textContent = t("Signing in…");
    try { await send("PUT", "/api/lending/adobe", { username: f.elements.username.value, password: f.elements.password.value }); toast(t("Signed in")); wireAdobe(sec); }
    catch (err) { toast(err.message || "Failed"); b.disabled = false; b.textContent = t("Sign in"); }
  };
}

// Back from a library's sign-in page: keep the token, then tidy the address.
async function finishLibrarySignIn() {
  const q = new URLSearchParams(location.search);
  const h = new URLSearchParams(location.hash.slice(1));
  const token = h.get("access_token") || q.get("access_token");
  const card = q.get("card") || h.get("state") || q.get("state");
  if (!token || !card) return;
  history.replaceState(null, "", location.pathname);
  try { await send("PUT", `/api/lending/cards/${enc(card)}/login`, { token }); toast(t("Signed in")); } catch (err) { toast(err.message || "Failed"); }
}

function openCard(card, redraw) {
  if (card.kind === "kopen") return browse(card, redraw);
  if (card.kind === "opds") return opds(card, null, null, []);
  if (card.kind === "overdrive") return odSearch(card);
  if (card.kind === "archive") return iaSearch(card);
}

// A catalog home page with shelves: a few books per shelf and a link to the rest.
function groupedItems(items, card) {
  const shelves = new Map();
  for (const it of items) {
    const k = it[0].group || "";
    if (!shelves.has(k)) shelves.set(k, []);
    shelves.get(k).push(it);
  }
  return [...shelves].map(([name, list]) => `<section class="cat-shelf">
      <div class="cat-shelf-head"><h3>${esc(name || t("Books"))}</h3>${list[0][0].group_url ? `<button class="link" data-group="${esc(list[0][0].group_url)}">${esc(t("See all"))} ›</button>` : ""}</div>
      <div class="cat-grid">${list.slice(0, 6).map(([e, i]) => bookTile(realCover(e.cover, e.title, e.author), e.title, e.author, "", e.open ? `<button class="btn primary" data-free="${i}">${esc(t("Add free"))}</button>` : e.borrow && card.signed_in ? `<button class="btn primary" data-borrow="${i}">${esc(t("Borrow"))}</button>` : e.borrow ? `<a class="btn" href="${esc(e.borrow)}" target="_blank" rel="noopener">${esc(t("Borrow at library"))}</a>` : "")).join("")}</div></section>`).join("");
}

async function opds(card, url, q, trail) {
  const panel = shelfPanel(card, `<p class="muted">Loading…</p>`);
  const body = panel.querySelector("[data-body]");
  if (!trail.length) panel.scrollIntoView({ behavior: "smooth" });
  let f;
  try { f = await send("GET", `/api/lending/opds?library=${enc(card.library)}${url ? `&url=${enc(url)}` : ""}${q ? `&q=${enc(q)}` : ""}${card.signed_in ? `&card=${enc(card.id)}` : ""}`); }
  catch (err) { body.innerHTML = `<p class="empty-note">${esc(err.message || "Could not load.")}</p>${cardLogin(card)}`; wireLogin(body, card, () => opds(card, url, q, trail)); return; }
  // Gutenberg lists books as links to a book page; its cover and EPUB addresses are fixed, so skip that step.
  for (const e of f.entries) {
    const g = /gutenberg\.org\/ebooks\/(\d+)(?:\.opds)?\/?$/.exec(e.nav || "");
    if (g && !e.open) { e.author ||= e.summary || ""; e.open = `https://www.gutenberg.org/ebooks/${g[1]}.epub3.images`; e.cover = `https://www.gutenberg.org/cache/epub/${g[1]}/pg${g[1]}.cover.medium.jpg`; e.nav = ""; }
  }
  const here = [...trail, { title: q ? `“${q}”` : f.title, url: f.url }];
  const navs = f.entries.map((e, i) => [e, i]).filter(([e]) => e.nav && !e.open);
  // Gutenberg lists books as links to a book page; show those as books, not menus.
  const bookish = navs.length > 0 && navs.every(([e]) => e.author || /\/ebooks\/\d+/.test(e.nav));
  const crumbs = `<nav class="crumbs">${here.map((c, i) => i < here.length - 1 ? `<button data-crumb="${i}">${esc(c.title)}</button><span>›</span>` : `<b>${esc(c.title)}</b>`).join("")}</nav>`;
  const search = f.search || q ? `<form class="od-search" data-q><input name="q" placeholder="Search ${esc(card.name)}" value="${esc(q || "")}"><button class="btn primary">Search</button></form>` : "";
  const items = f.entries.map((e, i) => [e, i]).filter(([e]) => e.open || e.borrow || (bookish && e.nav));
  const menus = bookish ? [] : navs;
  body.innerHTML = `${cardLogin(card)}${search}${crumbs}
    ${menus.length ? `<div class="cat-menu">${menus.map(([e, i]) => `<button data-nav="${i}"><b>${esc(e.title)}</b>${e.author ? `<em>${esc(e.author)}</em>` : ""}<span>›</span></button>`).join("")}</div>` : ""}
    ${items.some(([e]) => e.group) ? groupedItems(items, card) : items.length ? `<div class="cat-grid">${items.map(([e, i]) => bookTile(realCover(e.cover, e.title, e.author), e.title, e.author, "", e.open ? `<button class="btn primary" data-free="${i}">Add free</button>` : e.borrow && card.signed_in ? `<button class="btn primary" data-borrow="${i}">Borrow</button>` : e.borrow ? `<a class="btn" href="${esc(e.borrow)}" target="_blank" rel="noopener">Borrow at library</a>` : `<button class="btn" data-nav="${i}">Open</button>`)).join("")}</div>` : ""}
    ${!menus.length && !items.length ? `<p class="empty-note">Nothing here.</p>` : ""}
    ${f.next ? `<button class="btn more" data-next>More</button>` : ""}`;
  body.querySelectorAll("[data-nav]").forEach((b) => (b.onclick = () => opds(card, f.entries[b.dataset.nav].nav, null, here)));
  body.querySelectorAll("[data-group]").forEach((b) => (b.onclick = () => opds(card, b.dataset.group, null, here)));
  body.querySelectorAll("[data-crumb]").forEach((b) => (b.onclick = () => { const c = here[b.dataset.crumb]; opds(card, c.url, null, here.slice(0, +b.dataset.crumb)); }));
  body.querySelector("[data-next]")?.addEventListener("click", () => opds(card, f.next, null, trail));
  const form = body.querySelector("[data-q]");
  if (form) form.onsubmit = (e) => { e.preventDefault(); const v = form.elements.q.value.trim(); if (v) opds(card, here[0].url, v, here.slice(0, 1)); };
  wireLogin(body, card, () => opds(card, url, q, trail));
  body.querySelectorAll("[data-borrow]").forEach((b) => (b.onclick = async () => {
    const e = f.entries[b.dataset.borrow];
    b.disabled = true; b.textContent = t("Borrowing…");
    try {
      const r = await send("POST", "/api/lending/remote/borrow", { card: card.id, url: e.borrow, title: e.title });
      toast(r.adobe_error ? `${t("Borrowed, but only as LCP (Kobo can't open it):")} ${r.adobe_error}` : r.due ? `${t("Borrowed. Due")} ${when(r.due)}` : ADD_MSG[r.status] ?? t("Borrowed"));
      b.textContent = t("Borrowed ✓");
    } catch (err) { toast(err.message || "Failed"); b.disabled = false; b.textContent = t("Borrow"); }
  }));
  body.querySelectorAll("[data-free]").forEach((b) => (b.onclick = async () => {
    const e = f.entries[b.dataset.free];
    b.disabled = true; b.textContent = "Adding…";
    try {
      const r = await send("POST", "/api/lending/opds/get", { library: card.library, url: e.open, title: e.title });
      toast(ADD_MSG[r.status] ?? "Could not add");
      const ok = r.status === "ok" || r.status === "converted";
      b.textContent = ok ? "Added ✓" : "Add free"; b.disabled = ok;
    } catch (err) { toast(err.message || "Failed"); b.disabled = false; b.textContent = "Add free"; }
  }));
}

function odSearch(card) {
  const panel = shelfPanel(card, `<form class="od-search" data-q><input name="q" placeholder="Search ${esc(card.name)}" required><button class="btn primary">Search</button></form><div data-od></div><p class="muted small">Loans from OverDrive libraries happen on their site, as they issue them.</p>`);
  panel.scrollIntoView({ behavior: "smooth" });
  const form = panel.querySelector("[data-q]");
  const out = panel.querySelector("[data-od]");
  form.onsubmit = async (e) => {
    e.preventDefault();
    let r;
    try { r = await send("GET", `/api/lending/overdrive?library=${enc(card.library)}&q=${enc(form.elements.q.value)}`); } catch (err) { toast(err.message || "Failed"); return; }
    if (!r.api) { window.open(r.link, "_blank", "noopener"); return; }
    out.innerHTML = r.items.length ? `<div class="cat-grid">${r.items.map((x) => bookTile(realCover(x.cover, x.title, x.author), x.title, x.author, "", `<a class="btn" href="${esc(x.link)}" target="_blank" rel="noopener">Borrow at library</a>`)).join("")}</div>` : `<p class="empty-note">Nothing found. <a href="${esc(r.link)}" target="_blank" rel="noopener">Search on their site</a></p>`;
  };
  form.elements.q.focus({ preventScroll: true });
}

function iaSearch(card) {
  const panel = shelfPanel(card, `<form class="od-search" data-q><input name="q" placeholder="Title or author" required><label class="toggle"><input type="checkbox" name="free" checked> Free only</label><button class="btn primary">Search</button></form><div data-ia></div><p class="muted small">Public-domain books come straight to kOpen. Books the Archive only lends open on archive.org.</p>`);
  panel.scrollIntoView({ behavior: "smooth" });
  const form = panel.querySelector("[data-q]");
  const out = panel.querySelector("[data-ia]");
  form.onsubmit = async (e) => {
    e.preventDefault();
    out.innerHTML = `<p class="muted">Searching…</p>`;
    let r;
    try { r = await send("GET", `/api/lending/archive?library=${enc(card.library)}&q=${enc(form.elements.q.value)}`); } catch (err) { out.innerHTML = `<p class="empty-note">${esc(err.message || "Failed")}</p>`; return; }
    const items = form.elements.free.checked ? r.items.filter((x) => x.free) : r.items;
    out.innerHTML = items.length ? `<div class="cat-grid">${items.map((x) => bookTile(realCover(x.cover, x.title, x.author), x.title, x.author, x.year ? esc(x.year) : "", `${x.free ? `<button class="btn primary" data-ia-get="${esc(x.id)}">Add free</button>` : ""}<a class="btn" href="${esc(x.link)}" target="_blank" rel="noopener">${x.free ? "View" : "Borrow"}</a>`)).join("")}</div>` : `<p class="empty-note">Nothing found.</p>`;
    out.querySelectorAll("[data-ia-get]").forEach((b) => (b.onclick = async () => {
      b.disabled = true; b.textContent = "Adding…";
      try {
        const res = await send("POST", "/api/lending/archive/get", { library: card.library, id: b.dataset.iaGet });
        const ok = res.status === "ok" || res.status === "converted";
        toast(ADD_MSG[res.status] ?? "Could not add");
        b.textContent = ok ? "Added ✓" : "Add free"; b.disabled = ok;
      } catch (err) { toast(err.message || "Failed"); b.disabled = false; b.textContent = "Add free"; }
    }));
  };
  form.elements.q.focus({ preventScroll: true });
}

async function staffView(el) {
  if (!el) return;
  let s;
  try { s = await send("GET", "/api/lending/staff"); } catch { return; }
  if (!s.stock.length && !s.loans.length && !s.holds.length) { el.innerHTML = ""; return; }
  const rows = (list, f) => list.length ? list.map(f).join("") : `<p class="muted">None.</p>`;
  el.innerHTML = `<h3>Stock</h3>${rows(s.stock, (x) => `<div class="line"><span><b>${esc(x.book.title)}</b><br><em class="muted">${esc(x.library)} · ${x.available} of ${x.copies} free</em></span></div>`)}
    <h3>Out now</h3>${rows(s.loans, (x) => `<div class="line"><span><b>${esc(x.book.title)}</b><br><em class="muted">${esc(x.user)} · ${esc(x.library)} · due ${when(x.due)}</em></span><span class="actions"><button class="btn" data-checkin="${esc(x.id)}">Check in</button></span></div>`)}
    <h3>Holds</h3>${rows(s.holds, (x) => `<div class="line"><span><b>${esc(x.book.title)}</b><br><em class="muted">${esc(x.user)} · ${esc(x.library)} · since ${when(x.placed)}</em></span></div>`)}`;
  el.querySelectorAll("[data-checkin]").forEach((b) => (b.onclick = async () => { await send("POST", `/api/lending/loans/${enc(b.dataset.checkin)}/return`).catch(() => {}); staffView(el); }));
}

// search inside books

async function insideBooks(q) {
  const box = document.createElement("section");
  box.className = "panel inside";
  box.innerHTML = `<h2>Inside books</h2><p class="muted">Searching the text…</p>`;
  app.append(box);
  let hits;
  try { hits = await send("GET", `/api/search/text?q=${enc(q)}`); } catch { box.remove(); return; }
  if (!box.isConnected) return;
  const shown = hits.filter((h) => byId(h.id));
  if (!shown.length) { box.innerHTML = `<h2>Inside books</h2><p class="muted">No book mentions “${esc(q)}”.</p>`; return; }
  box.innerHTML = `<h2>Inside books</h2>` + shown.map((h) => {
    const b = byId(h.id);
    return `<a class="line hit" href="/store/book/${enc(b.id)}"><img src="${cover(b.id, 68, 100)}" alt=""><span><b>${esc(b.title)}</b> <em class="muted">${esc(b.author)} · ${h.count} ${h.count === 1 ? "match" : "matches"}${h.count >= 999 ? "+" : ""}</em><br><span class="snip">${esc(h.before)}<mark>${esc(h.match)}</mark>${esc(h.after)}</span></span></a>`;
  }).join("");
}

// recommendations

const hours = (m) => (m >= 60 ? `${Math.floor(m / 60)} h ${m % 60 ? (m % 60) + " min" : ""}`.trim() : `${m} min`);

function nextInSeries(b) {
  if (!b.series) return null;
  return books
    .filter((x) => x.series?.id === b.series.id && x.series.number > b.series.number)
    .sort((x, y) => x.series.number - y.series.number)[0] || null;
}

const STOP = new Set("the and for with that this from into your have will they their what when where which while about after before there these those then than were been being book books novel story stories one two les des une dans pour avec sur par qui que est son ses aux du de la le et en un il elle".split(" "));

function words(b) {
  if (!words.cache) words.cache = new Map();
  if (!words.cache.has(b.id)) {
    const text = `${b.title} ${strip(b.description)}`.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");
    words.cache.set(b.id, new Set(text.split(/[^a-z0-9]+/).filter((w) => w.length > 3 && !STOP.has(w))));
  }
  return words.cache.get(b.id);
}

// Books close to this one: same series, same author, shared collections and
// shared uncommon words in the description. Unread books first.
function similar(b, limit = 12) {
  const mine = words(b);
  const shelvesOf = (id) => shelves.filter((s) => s.items.includes(id)).map((s) => s.id);
  const myShelves = new Set(shelvesOf(b.id));
  const counts = new Map();
  for (const x of books) for (const w of words(x)) counts.set(w, (counts.get(w) || 0) + 1);
  return books
    .filter((x) => x.id !== b.id)
    .map((x) => {
      let score = 0;
      if (b.series && x.series?.id === b.series.id) score += 4;
      if (x.author === b.author) score += 3;
      score += shelvesOf(x.id).filter((s) => myShelves.has(s)).length * 2;
      for (const w of words(x)) if (mine.has(w)) score += 1 / Math.log2(1 + (counts.get(w) || 1));
      if (x.status === "finished") score *= 0.5;
      return [score, x];
    })
    .filter(([s]) => s >= 1)
    .sort((a, c) => c[0] - a[0])
    .slice(0, limit)
    .map(([, x]) => x);
}

function because() {
  words.cache = null;
  const liked = books
    .filter((b) => b.status === "finished" || (b.rating ?? 0) >= 4 || b.status === "reading")
    .sort((a, c) => (c.rating ?? 0) - (a.rating ?? 0) || c.last - a.last);
  for (const b of liked.slice(0, 5)) {
    const list = similar(b).filter((x) => x.status !== "finished");
    if (list.length >= 2) return shelf(`Because you read ${b.title}`, list, "");
  }
  return "";
}

// screensavers

const SS_TABS = [
  ["mine", "On my Kobo"],
  ["met", "The Met"],
  ["commons", "Wikimedia"],
  ["link", "ReaderBackdrop & links"],
  ["books", "My covers"],
  ["upload", "Upload"],
];

async function screensavers(params) {
  title("Screensavers");
  const tab = SS_TABS.some(([k]) => k === params.get("from")) ? params.get("from") : "mine";
  app.innerHTML = `<div class="ss-head">
      <div><p class="eyebrow">Sleep screens</p><h1>Screensavers</h1><p class="muted">Pick pictures for your reader's sleep screen. Each one is cropped to your screen here, then WayPoint copies the set to the Kobo.</p></div>
      <form class="ss-device" data-device><label>Reader <select name="screen"></select></label><label class="radio"><input type="checkbox" name="gray"> Black and white</label></form>
    </div>
    <nav class="ss-tabs">${SS_TABS.map(([k, label]) => `<a href="/store/screensavers?from=${k}" class="chip${k === tab ? " on" : ""}">${label}</a>`).join("")}</nav>
    <div class="ss-layout">
      <div class="ss-browse" data-browse><p class="muted">Loading…</p></div>
      <aside class="ss-preview" data-preview hidden></aside>
    </div>
    <details class="fold ss-help"><summary>Putting them on the Kobo</summary>
      <ol><li>On the Kobo, open <b>WayPoint</b> from the menu and tap <b>Screensavers</b>, then <b>Sync</b>. It copies the pictures switched on here.</li>
      <li>Go to <b>Settings › Energy saving and privacy</b> and turn on <b>Show book covers full screen</b>.</li>
      <li>The Kobo picks one at random each time it sleeps. To go back to normal, remove them all here and sync again.</li></ol></details>`;

  let state;
  try { state = await send("GET", "/api/screensavers"); } catch { app.querySelector("[data-browse]").innerHTML = `<p class="muted">Could not load your screensavers.</p>`; return; }
  const dev = app.querySelector("[data-device]");
  dev.elements.screen.innerHTML = state.screens.map((s) => `<option value="${esc(s.id)}">${esc(s.name)} · ${s.w}×${s.h}</option>`).join("");
  dev.elements.screen.value = state.settings.screen;
  dev.elements.gray.checked = state.settings.gray;
  const screenNow = () => state.screens.find((s) => s.id === dev.elements.screen.value) || state.screen;
  const grayNow = () => dev.elements.gray.checked || !screenNow().colour;
  dev.onchange = async () => {
    toast("Redrawing for your reader…");
    try { state = await send("PUT", "/api/screensavers/settings", { screen: dev.elements.screen.value, gray: dev.elements.gray.checked }); toast("Updated"); } catch { toast("Could not save"); }
    browse();
    if (current) show(current.item, current.kind);
  };

  const browseEl = app.querySelector("[data-browse]");
  const pane = app.querySelector("[data-preview]");
  let current = null;

  // The preview frame: a reader with the picture cropped exactly as the server will.
  function frame(src, look) {
    const s = screenNow();
    return `<div class="reader" data-ratio><div class="reader-screen${look.dark ? " dark" : ""}"><img src="${esc(src)}" alt="" referrerpolicy="no-referrer" draggable="false"></div><span class="reader-logo">kobo</span></div>
      <p class="muted small ss-size">${s.w} × ${s.h}${grayNow() ? " · black and white" : " · colour"}</p>`;
  }

  function paint(look) {
    const img = pane.querySelector(".reader-screen img");
    const scr = pane.querySelector(".reader-screen");
    if (!img) return;
    const s = screenNow();
    scr.style.aspectRatio = `${s.w} / ${s.h}`;
    img.style.objectFit = look.fit === "fit" ? "contain" : "cover";
    img.style.objectPosition = `${Math.round(look.fx * 100)}% ${Math.round(look.fy * 100)}%`;
    img.classList.toggle("gray", grayNow());
    scr.classList.toggle("dark", !!look.dark);
  }

  // Drag the picture inside the frame to move the crop.
  function draggable(look, after) {
    const scr = pane.querySelector(".reader-screen");
    const img = scr.querySelector("img");
    let start = null;
    scr.onpointerdown = (e) => {
      if (look.fit === "fit") return;
      start = { x: e.clientX, y: e.clientY, fx: look.fx, fy: look.fy };
      scr.setPointerCapture(e.pointerId);
      scr.classList.add("moving");
    };
    scr.onpointermove = (e) => {
      if (!start || !img.naturalWidth) return;
      const r = scr.getBoundingClientRect();
      const scale = Math.max(r.width / img.naturalWidth, r.height / img.naturalHeight);
      const spareX = img.naturalWidth * scale - r.width, spareY = img.naturalHeight * scale - r.height;
      if (spareX > 1) look.fx = Math.min(1, Math.max(0, start.fx - (e.clientX - start.x) / spareX));
      if (spareY > 1) look.fy = Math.min(1, Math.max(0, start.fy - (e.clientY - start.y) / spareY));
      paint(look);
    };
    scr.onpointerup = scr.onpointercancel = () => { if (start) { start = null; scr.classList.remove("moving"); after?.(); } };
  }

  function controls(look) {
    return `<div class="ss-controls">
      <div class="seg" role="group" aria-label="Layout"><button type="button" data-fit="fill" class="${look.fit !== "fit" ? "on" : ""}">Fill screen</button><button type="button" data-fit="fit" class="${look.fit === "fit" ? "on" : ""}">Whole picture</button></div>
      <div class="seg" role="group" aria-label="Border" ${look.fit === "fit" ? "" : "hidden"} data-paper><button type="button" data-dark="0" class="${look.dark ? "" : "on"}">White border</button><button type="button" data-dark="1" class="${look.dark ? "on" : ""}">Black border</button></div>
      <p class="muted small" data-hint>${look.fit === "fit" ? "The whole picture shows, with a border." : "Drag the picture to choose what shows."}</p></div>`;
  }

  function wire(look, changed) {
    pane.querySelectorAll("[data-fit]").forEach((b) => (b.onclick = () => {
      look.fit = b.dataset.fit;
      pane.querySelectorAll("[data-fit]").forEach((x) => x.classList.toggle("on", x === b));
      pane.querySelector("[data-paper]").hidden = look.fit !== "fit";
      pane.querySelector("[data-hint]").textContent = look.fit === "fit" ? "The whole picture shows, with a border." : "Drag the picture to choose what shows.";
      paint(look); changed?.();
    }));
    pane.querySelectorAll("[data-dark]").forEach((b) => (b.onclick = () => {
      look.dark = b.dataset.dark === "1";
      pane.querySelectorAll("[data-dark]").forEach((x) => x.classList.toggle("on", x === b));
      paint(look); changed?.();
    }));
    draggable(look, changed);
    paint(look);
  }

  function open() {
    pane.hidden = false;
    document.body.classList.add("ss-sheet");
    pane.querySelector("[data-close]").onclick = close;
    if (matchMedia("(max-width: 860px)").matches) pane.scrollTop = 0;
  }
  function close() { pane.hidden = true; current = null; document.body.classList.remove("ss-sheet"); browseEl.querySelectorAll(".ss-thumb.on").forEach((t) => t.classList.remove("on")); }

  // kind "mine": a saved screensaver. Otherwise a picture found elsewhere.
  function show(item, kind) {
    current = { item, kind };
    if (kind === "mine") {
      const look = { fit: item.fit, dark: item.dark, fx: item.fx, fy: item.fy };
      pane.innerHTML = `<button class="btn icon ss-close" data-close aria-label="Close">×</button>
        ${frame(`/api/screensavers/${enc(item.id)}/image?r=${item.rev}`, { fit: "fill", dark: false })}
        <h2>${esc(item.title)}</h2>${item.credit ? `<p class="muted small">${esc(item.credit)}${item.link ? ` · <a href="${esc(item.link)}" target="_blank" rel="noopener noreferrer">source</a>` : ""}</p>` : ""}
        <label class="radio"><input type="checkbox" data-on ${item.on ? "checked" : ""}> On my Kobo</label>
        <details class="ss-recrop"><summary class="btn">Change the crop</summary><div data-editor></div></details>
        <div class="actions start"><button class="btn" data-remove>Remove</button></div>`;
      open();
      // The saved picture is already cropped; show it as is.
      const img = pane.querySelector(".reader-screen img");
      pane.querySelector(".reader-screen").style.aspectRatio = `${screenNow().w} / ${screenNow().h}`;
      img.style.objectFit = "cover";
      pane.querySelector("[data-on]").onchange = async (e) => {
        try { Object.assign(item, await send("PUT", `/api/screensavers/${enc(item.id)}`, { on: e.target.checked })); toast(item.on ? "Goes to the Kobo" : "Kept here only"); browse(); } catch { toast("Could not save"); }
      };
      pane.querySelector("[data-remove]").onclick = async () => {
        if (!confirm(`Remove "${item.title}"?`)) return;
        try { await send("DELETE", `/api/screensavers/${enc(item.id)}`); toast("Removed. Sync WayPoint to clear it from the Kobo."); close(); state.items = state.items.filter((x) => x.id !== item.id); browse(); } catch { toast("Could not remove"); }
      };
      pane.querySelector(".ss-recrop").ontoggle = (e) => {
        if (!e.target.open) return;
        const ed = pane.querySelector("[data-editor]");
        ed.innerHTML = `${controls(look)}<button class="btn primary block" data-save>Save crop</button>`;
        // Edit on the original picture.
        pane.querySelector(".reader-screen img").src = `/api/screensavers/${enc(item.id)}/source`;
        wire(look);
        ed.querySelector("[data-save]").onclick = async () => {
          try { Object.assign(item, await send("PUT", `/api/screensavers/${enc(item.id)}`, { fit: look.fit, dark: look.dark, fx: look.fx, fy: look.fy })); toast("Saved"); show(item, "mine"); browse(); } catch (err) { toast(err.message || "Could not save"); }
        };
      };
      return;
    }

    const look = { fit: "fill", dark: false, fx: 0.5, fy: 0.5 };
    pane.innerHTML = `<button class="btn icon ss-close" data-close aria-label="Close">×</button>
      ${frame(item.full || item.thumb, look)}
      <h2>${esc(item.title || "Untitled")}</h2>${item.credit ? `<p class="muted small">${esc(item.credit)}${item.link ? ` · <a href="${esc(item.link)}" target="_blank" rel="noopener noreferrer">source</a>` : ""}</p>` : ""}
      ${controls(look)}
      <button class="btn primary block" data-add>Add to my Kobo</button>`;
    open();
    wire(look);
    pane.querySelector("[data-add]").onclick = async (e) => {
      const btn = e.currentTarget;
      btn.disabled = true; btn.textContent = "Adding…";
      try {
        let saved;
        if (item.blob) saved = await uploadBlob(item.blob, { title: item.title, source: item.source || "upload", ...look });
        else saved = await send("POST", "/api/screensavers", { url: item.full || item.url, title: item.title, credit: item.credit || "", link: item.link || "", source: item.source || "", ...look });
        state.items.unshift(saved);
        toast("Added. Sync WayPoint on your Kobo.");
        btn.textContent = "Added ✓";
      } catch (err) { toast(err.message || "Could not add"); btn.disabled = false; btn.textContent = "Add to my Kobo"; }
    };
  }

  async function uploadBlob(blob, o) {
    const q = new URLSearchParams({ title: o.title || "", source: o.source || "", fx: o.fx, fy: o.fy, fit: o.fit, dark: o.dark ? "true" : "false" });
    const res = await fetch(`/api/screensavers/upload?${q}`, { method: "POST", headers: { "content-type": blob.type || "application/octet-stream" }, body: blob });
    if (!res.ok) throw new Error((await res.text()) || "Upload failed");
    return res.json();
  }

  const thumbs = (list, kind) => `<ul class="ss-grid">${list.map((it, i) => `<li><button class="ss-thumb${kind === "mine" && !it.on ? " off" : ""}" data-i="${i}" type="button">
      <img src="${esc(kind === "mine" ? `/api/screensavers/${enc(it.id)}/image?r=${it.rev}` : it.thumb)}" alt="" loading="lazy" referrerpolicy="no-referrer">
      ${kind === "mine" && !it.on ? `<em>Off</em>` : ""}${kind !== "mine" && it.w && it.h && it.h > it.w ? `<em class="tall">Portrait</em>` : ""}
      <span>${esc(it.title || "Untitled")}</span></button></li>`).join("")}</ul>`;

  function pickable(list, kind) {
    browseEl.querySelectorAll(".ss-thumb").forEach((b) => (b.onclick = () => {
      browseEl.querySelectorAll(".ss-thumb.on").forEach((t) => t.classList.remove("on"));
      b.classList.add("on");
      show(list[b.dataset.i], kind);
    }));
  }

  async function searchCollection(src, label, hint) {
    browseEl.innerHTML = `<form class="od-search ss-search"><input name="q" placeholder="${esc(hint)}" autocomplete="off"><button class="btn primary">Search</button></form>
      <p class="muted small">${esc(label)}</p><div data-results><p class="muted">Loading…</p></div>`;
    const formEl = browseEl.querySelector("form");
    const out = browseEl.querySelector("[data-results]");
    let page = 1, q = "", list = [];
    const run = async (more) => {
      if (!more) { page = 1; list = []; out.innerHTML = `<p class="muted">Searching…</p>`; }
      let r;
      try { r = await send("GET", `/api/screensavers/find?src=${src}&q=${enc(q)}&page=${page}`); } catch (err) { out.innerHTML = `<p class="muted">${esc(err.message || "The collection did not answer.")}</p>`; return; }
      list = list.concat(r.items);
      out.innerHTML = list.length ? thumbs(list, "found") + (r.more ? `<button class="btn more" data-more>More</button>` : "") : `<p class="muted">Nothing found. Try another word.</p>`;
      pickable(list, "found");
      out.querySelector("[data-more]")?.addEventListener("click", () => { page++; run(true); });
    };
    formEl.onsubmit = (e) => { e.preventDefault(); q = formEl.elements.q.value.trim(); run(false); };
    run(false);
  }

  function browse() {
    const from = tab;
    if (from === "mine") {
      const on = state.items.filter((s) => s.on).length;
      browseEl.innerHTML = state.items.length
        ? `<p class="count">${plural(state.items.length, "screensaver")} · ${on} on the Kobo</p>${thumbs(state.items, "mine")}`
        : `<div class="empty-note">No screensavers yet. Find some in <a href="/store/screensavers?from=met">The Met</a>, <a href="/store/screensavers?from=link">ReaderBackdrop</a> or <a href="/store/screensavers?from=books">your own covers</a>.</div>`;
      pickable(state.items, "mine");
    } else if (from === "met") {
      searchCollection("met", "Public-domain art from The Metropolitan Museum of Art. Free to use.", "Search paintings, e.g. waves, forest, Hokusai");
    } else if (from === "commons") {
      searchCollection("commons", "Photos and art from Wikimedia Commons. Each picture shows its licence.", "Search, e.g. library, mountains, cat");
    } else if (from === "link") {
      browseEl.innerHTML = `<div class="panel ss-link">
          <h2>From ReaderBackdrop or any page</h2>
          <p class="muted">Find a screensaver on <a href="https://www.readerbackdrop.com/kobo-clara-screensavers" target="_blank" rel="noopener noreferrer">ReaderBackdrop</a> or another site, copy the page or picture address, and paste it here.</p>
          <form class="od-search"><input name="url" type="url" placeholder="https://www.readerbackdrop.com/backgrounds/…" autocomplete="off" required><button class="btn primary">Preview</button></form>
          <div data-peek></div></div>`;
      const f = browseEl.querySelector("form");
      f.onsubmit = async (e) => {
        e.preventDefault();
        const url = f.elements.url.value.trim();
        const box = browseEl.querySelector("[data-peek]");
        box.innerHTML = `<p class="muted">Looking…</p>`;
        try {
          const r = await send("GET", `/api/screensavers/peek?url=${enc(url)}`);
          box.innerHTML = "";
          const host = new URL(url).hostname.replace(/^www\./, "");
          show({ title: r.title || "", full: r.image, thumb: r.image, url, link: url, credit: host === "readerbackdrop.com" ? "ReaderBackdrop" : host, source: host }, "found");
        } catch (err) { box.innerHTML = `<p class="muted">${esc(err.message || "Nothing found there.")}</p>`; }
      };
    } else if (from === "books") {
      const withCovers = books.slice().sort((a, b) => b.last - a.last || b.added - a.added).slice(0, 60);
      const list = withCovers.map((b) => ({ id: b.id, title: b.title, thumb: cover(b.id, 300, 450), full: cover(b.id, 1200, 1800), source: "cover", w: 2, h: 3 }));
      browseEl.innerHTML = list.length ? `<p class="count">Covers from your library, most recent reads first.</p>${thumbs(list, "found")}` : `<div class="empty-note">No books yet.</div>`;
      browseEl.querySelectorAll(".ss-thumb").forEach((b) => (b.onclick = async () => {
        browseEl.querySelectorAll(".ss-thumb.on").forEach((t) => t.classList.remove("on"));
        b.classList.add("on");
        const it = list[b.dataset.i];
        try { const blob = await (await fetch(it.full)).blob(); show({ ...it, blob }, "found"); } catch { toast("Could not load that cover"); }
      }));
    } else if (from === "upload") {
      browseEl.innerHTML = `<label class="dropzone ss-drop"><span class="drop-icon"><svg viewBox="0 0 24 24" width="40" height="40" fill="none" stroke="currentColor" stroke-width="1.6"><rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="m21 17-5-5-9 8"/></svg></span><b>Drop a picture</b><span class="muted">or <u>choose one</u> · JPEG or PNG, up to 25 MB</span><input type="file" accept="image/jpeg,image/png"></label>`;
      const drop = browseEl.querySelector(".ss-drop");
      const take = (file) => {
        if (!file || !/^image\/(jpeg|png)$/.test(file.type)) { toast("Use a JPEG or PNG picture"); return; }
        const url = URL.createObjectURL(file);
        show({ title: file.name.replace(/\.[^.]+$/, ""), full: url, thumb: url, blob: file, source: "upload" }, "found");
      };
      drop.querySelector("input").onchange = (e) => take(e.target.files[0]);
      drop.ondragover = (e) => { e.preventDefault(); drop.classList.add("over"); };
      drop.ondragleave = () => drop.classList.remove("over");
      drop.ondrop = (e) => { e.preventDefault(); drop.classList.remove("over"); take(e.dataTransfer.files[0]); };
    }
  }
  browse();
}

async function upgradePanel() {
  const el = app.querySelector("[data-upgrade]");
  if (!el) return;
  let s;
  try { s = await send("GET", "/api/upgrade-settings"); } catch { el.innerHTML = `<p class="muted">${esc(t("Could not load."))}</p>`; return; }
  const opt = (v, label) => `<label class="line"><span><input type="radio" name="upg" value="${v}" ${s.mode === v ? "checked" : ""}> ${esc(t(label))}</span></label>`;
  el.innerHTML = `${opt("block", "Block updates")}${opt("kobo", "Pass on Kobo's updates")}${opt("custom", "Offer my own firmware")}
    <div data-upg-custom ${s.mode === "custom" ? "" : "hidden"}>
      <input name="upg-url" placeholder="https://…/kobo-update-x.y.z.zip" value="${esc(s.url || "")}">
      <input name="upg-version" placeholder="${esc(t("Version, e.g. 4.47.0"))}" value="${esc(s.version || "")}">
      <input name="upg-notes" placeholder="${esc(t("Release notes address (optional)"))}" value="${esc(s.notes || "")}">
      <button class="btn" data-upg-save>${esc(t("Save"))}</button>
    </div>`;
  const save = async (mode) => {
    const body = { mode, url: el.querySelector("[name=upg-url]").value.trim(), version: el.querySelector("[name=upg-version]").value.trim(), notes: el.querySelector("[name=upg-notes]").value.trim() };
    try { await send("PUT", "/api/upgrade-settings", body); toast(t("Saved.")); upgradePanel(); } catch (e) { toast(e.message); }
  };
  el.querySelectorAll("[name=upg]").forEach((r) => (r.onchange = () => {
    if (r.value === "custom") el.querySelector("[data-upg-custom]").hidden = false;
    else save(r.value);
  }));
  el.querySelector("[data-upg-save]").onclick = () => save("custom");
}
