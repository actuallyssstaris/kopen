// kopen store pages. Everything is drawn from /api/books.

const app = document.getElementById("app");
const KEY = document.body.dataset.key;
const PER_PAGE = 12;
let books = [];

const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const cover = (id, w = 355, h = 530) => `/${KEY}/covers/${id}/${w}/${h}/false/image.jpg`;
const byId = (id) => books.find((b) => b.id === id);
const slug = (s) => encodeURIComponent(s);
const size = (n) => (n > 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB");
const when = (s) => (s ? new Date(s * 1000).toLocaleDateString() : "");
const STATE = { unread: "Unread", reading: "Reading", finished: "Finished" };

function toast(text) {
  const t = document.getElementById("toast");
  t.textContent = text;
  t.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => (t.hidden = true), 2500);
}

function stars(rating, big = false) {
  const star = (on) => `<svg viewBox="0 0 24 24" fill="${on ? "#bf0000" : "none"}" stroke="#bf0000" stroke-width="1.6"><path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"/></svg>`;
  const label = rating ? `Rated ${rating} out of 5` : "Not rated";
  return `<span class="stars${big ? " big" : ""}" role="img" aria-label="${label}">${[1, 2, 3, 4, 5].map((n) => star(rating >= n)).join("")}</span>`;
}

function coverBox(b, w, h) {
  return `<div class="cover"><span class="fallback">${esc(b.title)}</span><img src="${cover(b.id, w, h)}" alt="" loading="lazy"></div>`;
}

function seriesLine(b) {
  return b.series ? `Book ${esc(b.series.number)} - <a href="/store/series/${b.series.id}">${esc(b.series.name)}</a>` : "";
}

function authorLink(b) {
  return b.author ? `<a href="/store/author/${slug(b.author)}">${esc(b.author)}</a>` : "Unknown author";
}

function card(b) {
  const meter = b.status === "reading" ? `<progress class="meter" max="100" value="${b.percent.toFixed(0)}"></progress>` : "";
  return `<a class="card" href="/store/book/${b.id}">${coverBox(b, 149, 223)}${meter}<span class="title">${esc(b.title)}</span><span class="who">${esc(b.author)}</span></a>`;
}

function shelf(title, list, more) {
  if (!list.length) return "";
  const link = more ? `<a href="${more}">See all</a>` : "";
  return `<section class="shelf"><div class="shelf-head"><h2>${esc(title)}</h2>${link}</div><div class="row">${list.map(card).join("")}</div></section>`;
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

// pages

function home() {
  document.title = "kopen";
  const reading = books.filter((b) => b.status === "reading").sort((a, b) => b.percent - a.percent);
  const recent = [...books].sort(sorters.added).slice(0, 14);
  const unread = books.filter((b) => b.status === "unread");
  const finished = books.filter((b) => b.status === "finished");
  const rated = books.filter((b) => b.rating).sort(sorters.rating);

  const series = new Map();
  for (const b of books) if (b.series) (series.get(b.series.id) ?? series.set(b.series.id, []).get(b.series.id)).push(b);
  const seriesShelves = [...series.values()]
    .filter((list) => list.length > 1)
    .map((list) => shelf(list[0].series.name, list.sort(sorters.series), `/store/series/${list[0].series.id}`))
    .join("");

  if (!books.length) {
    app.innerHTML = `<h1>Your library is empty</h1><p class="empty">Drop EPUB files on the <a href="/drop">Add books</a> page.</p>`;
    return;
  }

  app.innerHTML =
    shelf("Continue reading", reading, "/store/search?status=reading") +
    shelf("Recently added", recent, "/store/search?sort=added") +
    shelf("Your top rated", rated, "/store/search?sort=rating") +
    seriesShelves +
    shelf("Not started", unread, "/store/search?status=unread") +
    shelf("Finished", finished, "/store/search?status=finished");
}

function list(title, items, params, base) {
  const status = params.get("status") || "";
  const sort = params.get("sort") || (base.includes("/series/") ? "series" : "title");
  const page = Math.max(1, parseInt(params.get("page") || "1", 10));

  let found = items.filter((b) => !status || b.status === status);
  found = [...found].sort(sorters[sort] || sorters.title);

  const total = found.length;
  const pages = Math.max(1, Math.ceil(total / PER_PAGE));
  const from = (page - 1) * PER_PAGE;
  const shown = found.slice(from, from + PER_PAGE);

  const link = (changes) => {
    const p = new URLSearchParams(params);
    for (const [k, v] of Object.entries(changes)) v ? p.set(k, v) : p.delete(k);
    if (!("page" in changes)) p.delete("page");
    const s = p.toString();
    return base + (s ? "?" + s : "");
  };

  const chips = ["", "unread", "reading", "finished"]
    .map((s) => `<a class="chip${s === status ? " on" : ""}" href="${link({ status: s })}">${s ? STATE[s] : "All"}</a>`)
    .join("");

  const options = [
    ["title", "Title A-Z"], ["title-desc", "Title Z-A"], ["author", "Author"], ["added", "Recently added"],
    ["rating", "Highest rated"], ["progress", "Progress"], ["series", "Series order"],
  ].map(([v, l]) => `<option value="${v}"${v === sort ? " selected" : ""}>${l}</option>`).join("");

  const rows = shown.map((b) => `
    <li class="result">
      <a href="/store/book/${b.id}">${coverBox(b, 149, 223)}</a>
      <div>
        <h3><a href="/store/book/${b.id}">${esc(b.title)}</a></h3>
        <dl><dd>by ${authorLink(b)}</dd>${b.series ? `<dd>${seriesLine(b)}</dd>` : ""}</dl>
        ${stars(b.rating)}
        <p class="synopsis">${esc(strip(b.description))}</p>
      </div>
      <div class="side">
        <span class="state">${b.status === "reading" ? `${b.percent.toFixed(0)}% read` : STATE[b.status]}</span>
        <a class="btn primary" href="/read/${b.id}">${b.status === "reading" ? "Continue" : "Read now"}</a>
      </div>
    </li>`).join("");

  let pager = "";
  if (pages > 1) {
    const nums = [];
    for (let n = 1; n <= pages; n++) {
      if (n === 1 || n === pages || Math.abs(n - page) <= 2) nums.push(n === page ? `<span class="on">${n}</span>` : `<a href="${link({ page: String(n) })}">${n}</a>`);
      else if (nums[nums.length - 1] !== "<span>…</span>") nums.push("<span>…</span>");
    }
    const prev = page > 1 ? `<a href="${link({ page: String(page - 1) })}" aria-label="Previous">‹</a>` : "";
    const next = page < pages ? `<a href="${link({ page: String(page + 1) })}" aria-label="Next">›</a>` : "";
    pager = `<nav class="pages">${prev}${nums.join("")}${next}</nav>`;
  }

  app.innerHTML = `
    <div class="crumbs"><a href="/store">Home</a> / ${esc(title)}</div>
    <h1>${esc(title)}</h1>
    <div class="filters">${chips}<select aria-label="Sort by" data-sort>${options}</select>${status ? `<a class="clear" href="${link({ status: "" })}">Clear All</a>` : ""}</div>
    <p class="count">${total ? `Showing ${from + 1} - ${from + shown.length} of ${total} results` : "No books found"}</p>
    <ul class="results">${rows}</ul>${pager}`;

  app.querySelector("[data-sort]").onchange = (e) => go(link({ sort: e.target.value }));
}

function strip(html) {
  const d = document.createElement("div");
  d.innerHTML = html || "";
  return d.textContent;
}

function search(params) {
  const q = params.get("q") || "";
  document.querySelector(".search input").value = q;
  const items = q ? books.filter((b) => matches(b, q)) : books;
  document.title = q ? `${q} - kopen` : "All books - kopen";
  list(q ? `Results for "${q}"` : "All books", items, params, "/store/search");
}

function series(id, params) {
  const items = books.filter((b) => b.series?.id === id);
  if (!items.length) return missing();
  document.title = `${items[0].series.name} - kopen`;
  list(`${items[0].series.name} series`, items, params, `/store/series/${id}`);
}

function author(name, params) {
  const items = books.filter((b) => b.author === name);
  if (!items.length) return missing();
  document.title = `${name} - kopen`;
  list(name, items, params, `/store/author/${slug(name)}`);
}

function missing() {
  document.title = "Not found - kopen";
  app.innerHTML = `<h1>Not found</h1><p class="empty"><a href="/store">Back to the store</a></p>`;
}

function book(id) {
  const b = byId(id);
  if (!b) return missing();
  document.title = `${b.title} - kopen`;

  const file = `${b.title.replace(/[^\w\- ]+/g, "").trim() || "book"}.${b.format === "KEPUB" ? "kepub.epub" : "epub"}`;
  const others = b.series ? books.filter((x) => x.series?.id === b.series.id && x.id !== b.id).sort(sorters.series) : [];
  const more = books.filter((x) => x.author === b.author && x.id !== b.id);
  const text = strip(b.description);
  const progress = b.status === "reading" ? `${b.percent.toFixed(0)}% read` : STATE[b.status];

  app.innerHTML = `
    <div class="crumbs"><a href="/store">Home</a> / ${b.series ? `<a href="/store/series/${b.series.id}">${esc(b.series.name)}</a> / ` : ""}${esc(b.title)}</div>
    <div class="book">
      ${coverBox(b, 355, 530)}
      <div class="info">
        <h1>${esc(b.title)}</h1>
        ${stars(b.rating)} <span class="muted">${b.rating ? "Your rating" : ""}</span>
        <p class="by">by ${authorLink(b)}</p>
        ${b.series ? `<p class="by">${seriesLine(b)}</p>` : ""}
        <div class="desc${text.length > 600 ? " short" : ""}">${text ? `<p>${esc(text)}</p>` : `<p class="muted">No synopsis.</p>`}</div>
        ${text.length > 600 ? `<button class="more" data-more>See more</button>` : ""}
      </div>
      <aside class="box">
        <span class="big">${progress}</span>
        ${b.status === "reading" ? `<progress class="meter" max="100" value="${b.percent.toFixed(0)}"></progress>` : ""}
        <a class="btn primary block" href="/read/${b.id}">${b.status === "reading" ? "Continue reading" : "Read now"}</a>
        <a class="btn block" href="/${KEY}/download/${b.id}/${b.format}/${encodeURIComponent(file)}" download>Download ${b.format}</a>
        <p class="muted">On your Kobo, sync to get it in My Books.</p>
      </aside>
    </div>

    <section class="about">
      <h2>About this book</h2>
      <div class="stats">
        <div><b>${size(b.size)}</b><span>File size</span></div>
        <div><b>${b.format}</b><span>Format</span></div>
        <div><b>${b.status === "reading" ? b.percent.toFixed(0) + "%" : STATE[b.status]}</b><span>Progress</span></div>
      </div>
      <details open><summary>Book details</summary>
        <table class="facts">
          <tr><th>Title</th><td>${esc(b.title)}</td></tr>
          <tr><th>Author</th><td>${esc(b.author)}</td></tr>
          ${b.series ? `<tr><th>Series</th><td>${esc(b.series.name)}, book ${esc(b.series.number)}</td></tr>` : ""}
          <tr><th>Added</th><td>${when(b.added)}</td></tr>
          <tr><th>File format</th><td>${b.format}</td></tr>
          <tr><th>File size</th><td>${size(b.size)}</td></tr>
        </table>
      </details>
      <details><summary>How to read</summary><p class="muted">Read it here in the browser, or sync your Kobo. Progress is shared between both.</p></details>
    </section>

    ${shelf("In this series", others, b.series ? `/store/series/${b.series.id}` : "")}
    ${shelf(`More by ${b.author}`, more, `/store/author/${slug(b.author)}`)}

    <section class="review">
      <h2>Rating and review</h2>
      <div data-review></div>
    </section>`;

  const btn = app.querySelector("[data-more]");
  if (btn) btn.onclick = () => { app.querySelector(".desc").classList.remove("short"); btn.remove(); };

  reviewBox(b);
}

function reviewBox(b, editing = false) {
  const el = app.querySelector("[data-review]");
  const has = b.rating || b.review_title || b.review_body;

  if (has && !editing) {
    el.innerHTML = `<div class="mine">${stars(b.rating)}<h4>${esc(b.review_title)}</h4><p>${esc(b.review_body)}</p><button class="btn grey" data-edit>Edit</button></div>`;
    el.querySelector("[data-edit]").onclick = () => reviewBox(b, true);
    return;
  }

  let rating = b.rating || 0;
  el.innerHTML = `
    <form>
      <span class="stars big" data-pick>${[1, 2, 3, 4, 5].map((n) => `<button type="button" data-n="${n}" aria-label="${n} stars"></button>`).join("")}</span>
      <input name="title" placeholder="Title" maxlength="200" value="${esc(b.review_title)}">
      <textarea name="body" placeholder="What did you think?" maxlength="5000">${esc(b.review_body)}</textarea>
      <div><button class="btn primary">Save</button>${has ? ` <button type="button" class="btn grey" data-cancel>Cancel</button>` : ""}</div>
    </form>`;

  const paint = () => el.querySelectorAll("[data-n]").forEach((s) => (s.innerHTML = stars(+s.dataset.n <= rating ? 1 : 0).match(/<svg.*?<\/svg>/)[0]));
  el.querySelectorAll("[data-n]").forEach((s) => (s.onclick = () => { rating = +s.dataset.n === rating ? 0 : +s.dataset.n; paint(); }));
  paint();

  const cancel = el.querySelector("[data-cancel]");
  if (cancel) cancel.onclick = () => reviewBox(b);

  el.querySelector("form").onsubmit = async (e) => {
    e.preventDefault();
    const f = new FormData(e.target);
    const body = { rating: rating || null, title: f.get("title"), body: f.get("body") };
    const res = await fetch(`/api/books/${b.id}/review`, { method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
    if (!res.ok) return toast("Could not save");
    Object.assign(b, { rating: body.rating, review_title: body.title.trim(), review_body: body.body.trim() });
    toast("Saved");
    book(b.id);
  };
}

// router

function route() {
  const url = new URL(location.href);
  const parts = url.pathname.replace(/^\/store\/?/, "").split("/").filter(Boolean).map(decodeURIComponent);
  window.scrollTo(0, 0);

  if (!parts.length) return home();
  if (parts[0] === "search") return search(url.searchParams);
  if (parts[0] === "book" && parts[1]) return book(parts[1]);
  if (parts[0] === "series" && parts[1]) return series(parts[1], url.searchParams);
  if (parts[0] === "author" && parts[1]) return author(parts[1], url.searchParams);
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

// search box with suggestions

const form = document.querySelector(".search");
const input = form.querySelector("input");
const box = form.querySelector(".suggest");
let pick = -1;

function hideSuggest() { box.hidden = true; pick = -1; }

input.addEventListener("input", () => {
  const q = input.value.trim();
  const hits = q.length < 2 ? [] : books.filter((b) => matches(b, q)).slice(0, 6);
  pick = -1;
  box.innerHTML = hits.map((b) => `<li><a href="/store/book/${b.id}"><img src="${cover(b.id, 64, 96)}" alt=""><span>${esc(b.title)}<small>${esc(b.author)}${b.series ? " · " + esc(b.series.name) : ""}</small></span></a></li>`).join("");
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
  go(q ? `/store/search?q=${encodeURIComponent(q)}` : "/store/search");
});

// start

fetch("/api/books")
  .then((r) => {
    if (r.status === 401) location.href = "/";
    return r.json();
  })
  .then((data) => { books = data; route(); })
  .catch(() => { app.innerHTML = `<p class="empty">Could not load your library.</p>`; });

// Covers that fail to load fall back to the title block.
document.addEventListener("error", (e) => {
  if (e.target.tagName === "IMG") e.target.closest(".suggest") ? (e.target.style.visibility = "hidden") : e.target.remove();
}, true);
