// Details comments review (2026-12-17): mounts the real `DetailCommentsSection` (and through it
// `ShelfRow` and `CommentDetailSheet`) in a real Chromium (Edge/Chrome headless) with the real
// app.css and the English strings, fed with fake comments (long, short, review, spoiler, with
// and without rating). It measures what `DetailCommentsSection.kt` fixes in code:
//   - card width × height (340 × 210 dp in a LazyRow, whose unbounded width makes the
//     `BoxWithConstraints` take the >= 720 dp branch), 12 dp apart,
//   - rating and likes on one line, body lines (5, or 4 when the Review chip takes room),
//   - the row bleeding to the page edges with the first card aligned with the title, and the
//     initial scroll position,
//   - the sheet footer strings and colours,
//   - the loading skeleton (3 `LoadingCommentCard`), the error with Retry, and pagination
//     (the next page is asked for when the last visible card is within 3 of the end, with a
//     loading card at the end meanwhile).
// No user data, no network: the page is a local file.
//
// Usage (Windows, from the repo root):
//   node tools/review-comments-chromium.mjs [path-to-msedge-or-chrome] [screenshot.png]
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const desktop = join(root, "apps/desktop");
const ui = join(desktop, "ui/src");
const vite = join(desktop, "node_modules/.bin", process.platform === "win32" ? "vite.CMD" : "vite");
const browser =
  process.argv[2] ??
  (process.platform === "win32"
    ? "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
    : "google-chrome");
const screenshot = process.argv[3];
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-comments-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const PAGE_PAD = 28;

let child;
try {
  writeFileSync(
    join(work, "entry.svelte.ts"),
    `import { mount } from "svelte";
import DetailCommentsSection from ${JSON.stringify(posix(join(ui, "lib/details/DetailCommentsSection.svelte")))};
import { i18n } from ${JSON.stringify(posix(join(ui, "lib/i18n.svelte.ts")))};
import en from ${JSON.stringify(posix(join(desktop, "ui/public/i18n/en.json")))};
i18n.fallback = en as any;
i18n.messages = en as any;
i18n.loaded = true;
const long = "I'll open by saying I am not a fan of Villeneuve. In fact, I think he's a hack whose only genuine talent is making stupid people falsely think they are actually quite smart. ".repeat(3);
const base = { authorUsername: "user", createdAt: "2024-03-01T10:00:00Z", hasSpoilerContent: false, review: false, rating: 5 };
const comments = [
  { ...base, id: 1, authorDisplayName: "Reverse the enshittification, Trakt.", comment: "Basically, it's a 150-minute trailer for the sequel(s).", likes: 49 },
  { ...base, id: 2, authorDisplayName: "Mexie Mex", comment: long, review: true, rating: 6, likes: 29 },
  { ...base, id: 3, authorDisplayName: "SanIslas63", comment: "In two words, \\"Painfully Boring\\" .", likes: 26 },
  { ...base, id: 4, authorDisplayName: "pkowol", comment: long, rating: 4, likes: 24 },
  { ...base, id: 5, authorDisplayName: "Josh Deakin", comment: long, review: true, hasSpoilerContent: true, rating: 9, likes: 12 },
  { ...base, id: 6, authorDisplayName: "No rating", comment: "Short.", rating: null, likes: 1234567 },
  { ...base, id: 7, authorDisplayName: "Tiger", comment: long, likes: 12 },
  { ...base, id: 8, authorDisplayName: "JC", comment: long, review: true, rating: 3, likes: 16 },
  // A full Trakt page is 10+ comments: enough cards to squeeze a row that lets them shrink.
  ...Array.from({ length: 10 }, (_, i) => ({ ...base, id: 100 + i, authorDisplayName: "Viewer " + i, comment: long, rating: 4, likes: 20 + i })),
];
// Main row: page 1 of 3; \`onLoadMore\` appends a page of 10 after 300 ms, like \`DetailsView\`.
const main = $state<any>({ comments, isLoading: false, isLoadingMore: false, canLoadMore: true, error: null,
  showHeader: true, pagePadding: ${PAGE_PAD}, onRetry: () => {}, onLoadMore: () => {} });
let page = 1;
const loadMoreCalls: number[] = [];
main.onLoadMore = () => {
  loadMoreCalls.push(page + 1);
  main.isLoadingMore = true;
  setTimeout(() => {
    page += 1;
    main.comments = [...main.comments, ...Array.from({ length: 10 }, (_, i) => ({ ...base, id: page * 1000 + i, authorDisplayName: "Page " + page + " #" + i, comment: long, likes: i }))];
    main.canLoadMore = page < 3;
    main.isLoadingMore = false;
  }, 300);
};
const loading = { comments: [], isLoading: true, showHeader: true, pagePadding: ${PAGE_PAD} };
let retries = 0;
const failed = { comments: [], error: "Failed to load comments", showHeader: true, pagePadding: ${PAGE_PAD}, onRetry: () => { retries += 1; } };
(window as any).review = { main, loadMoreCalls, retries: () => retries };
mount(DetailCommentsSection, { target: document.getElementById("section")!, props: main });
mount(DetailCommentsSection, { target: document.getElementById("loading")!, props: loading as any });
mount(DetailCommentsSection, { target: document.getElementById("error")!, props: failed as any });
`,
  );
  writeFileSync(
    join(work, "vite.config.mjs"),
    `import { svelte } from ${JSON.stringify(posix(join(desktop, "node_modules/@sveltejs/vite-plugin-svelte/src/index.js")))};
export default { logLevel: "warn", plugins: [svelte({ configFile: false })],
  build: { outDir: "dist", emptyOutDir: true, minify: false, cssCodeSplit: false,
    lib: { entry: "entry.svelte.ts", formats: ["iife"], name: "H", fileName: () => "h.js", cssFileName: "h" } } };\n`,
  );
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });
  // `DetailsView` puts each section in `.detail-section` inside a column padded by the page
  // padding (`--page-pad`).
  writeFileSync(
    join(work, "page.html"),
    `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/h.css">
<style>body{margin:0;background:#0d0d0d;color:#fff}
.page{width:1400px;padding:24px ${PAGE_PAD}px;box-sizing:border-box;--page-pad:${PAGE_PAD}px}
.detail-section{display:flex;flex-direction:column;gap:14px;padding-bottom:20px}</style></head>
<body><div class="page"><section class="detail-section"><div id="section"></div></section>
<section class="detail-section"><div id="loading"></div></section>
<section class="detail-section"><div id="error"></div></section></div>
<script src="dist/h.js"></script></body></html>`,
  );

  const port = 9300 + Math.floor(Math.random() * 500);
  child = spawn(browser, [
    "--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(work, "profile")}`,
    "--allow-file-access-from-files", "--window-size=1400,1000", "--force-device-scale-factor=1",
    `--remote-debugging-port=${port}`, pathToFileURL(join(work, "page.html")).href,
  ], { stdio: "ignore" });

  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((entry) => entry.type === "page" && entry.url.startsWith("file:"));
    } catch {}
  }
  if (!target) throw new Error("browser did not start");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done) => ws.addEventListener("open", done, { once: true }));
  let nextId = 0;
  const pending = new Map();
  ws.addEventListener("message", (event) => {
    const message = JSON.parse(event.data);
    if (message.id && pending.has(message.id)) {
      pending.get(message.id)(message);
      pending.delete(message.id);
    }
  });
  const send = (method, params = {}) =>
    new Promise((done) => {
      const id = ++nextId;
      pending.set(id, done);
      ws.send(JSON.stringify({ id, method, params }));
    });
  const evaluate = async (expression) => {
    const reply = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (reply.result.exceptionDetails) throw new Error(JSON.stringify(reply.result.exceptionDetails));
    return reply.result.result.value;
  };

  for (let i = 0; i < 50 && !(await evaluate(`!!document.querySelector(".comment-card")`)); i++) await sleep(100);
  await sleep(500);

  const out = await evaluate(`(() => {
    const row = document.querySelector("#section .shelf-scroll");
    const title = document.querySelector("#section .comments-title");
    const page = document.querySelector(".page").getBoundingClientRect();
    const rowRect = row.getBoundingClientRect();
    const cards = [...document.querySelectorAll("#section .comment-card")];
    const lines = (el) => {
      const style = getComputedStyle(el);
      return Math.round(el.getBoundingClientRect().height / parseFloat(style.lineHeight));
    };
    const visibleLines = (el) => {
      // Lines actually painted: the text's own rects clipped to the element box.
      const box = el.getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(el);
      const tops = new Set([...range.getClientRects()].filter((r) => r.bottom <= box.bottom + 0.5).map((r) => Math.round(r.top)));
      return tops.size;
    };
    return {
      rowLeftFromPage: Math.round(rowRect.left - page.left),
      rowRightFromPage: Math.round(page.right - rowRect.right),
      firstCardMinusTitleLeft: Math.round(cards[0].getBoundingClientRect().left - title.getBoundingClientRect().left),
      initialScrollLeft: row.scrollLeft,
      rowDisplay: getComputedStyle(row).display,
      gaps: cards.slice(1, 4).map((card, i) => Math.round(card.getBoundingClientRect().left - cards[i].getBoundingClientRect().right)),
      cards: cards.map((card) => {
        const footer = card.querySelector(".comment-footer");
        const spans = [...footer.querySelectorAll("span")];
        const body = card.querySelector(".comment-body");
        const chip = card.querySelector(".review-chip");
        const style = getComputedStyle(card);
        return {
          author: card.querySelector(".author-name").textContent,
          w: Math.round(card.getBoundingClientRect().width),
          h: Math.round(card.getBoundingClientRect().height),
          bg: style.backgroundColor,
          footer: spans.map((s) => s.textContent).join(" | "),
          footerOneLine: spans.every((s) => Math.round(s.getBoundingClientRect().top) === Math.round(spans[0].getBoundingClientRect().top)) && spans.every((s) => lines(s) === 1),
          footerH: Math.round(footer.getBoundingClientRect().height),
          footerColor: getComputedStyle(spans[0]).color,
          bodyColor: getComputedStyle(body).color,
          bodyVisibleLines: visibleLines(body),
          bodyH: Math.round(body.getBoundingClientRect().height),
          bodyW: Math.round(body.getBoundingClientRect().width),
          bodyBottomInsideCard: body.getBoundingClientRect().bottom <= card.getBoundingClientRect().bottom - 16 + 0.5,
          chipH: chip ? Math.round(chip.getBoundingClientRect().height) : null,
          chipBg: chip ? getComputedStyle(chip).backgroundColor : null,
        };
      }),
    };
  })()`);

  if (screenshot) {
    const shot = await send("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: 1400, height: 760, scale: 1 } });
    writeFileSync(screenshot, Buffer.from(shot.result.data, "base64"));
    out.screenshot = screenshot;
  }

  // Loading skeleton, error + Retry.
  out.loading = await evaluate(`(() => {
    const cards = [...document.querySelectorAll("#loading .loading-card")];
    const rail = document.querySelector("#loading .comments-loading-rail");
    const page = document.querySelector(".page").getBoundingClientRect();
    return {
      cards: cards.length,
      sizes: cards.map((card) => Math.round(card.getBoundingClientRect().width) + "x" + Math.round(card.getBoundingClientRect().height)),
      bg: cards[0] && getComputedStyle(cards[0]).backgroundColor,
      bones: cards[0] && [...cards[0].querySelectorAll(".bone")].map((b) => Math.round(b.getBoundingClientRect().width) + "x" + Math.round(b.getBoundingClientRect().height)),
      lastBoneBottomGap: cards[0] && Math.round(cards[0].getBoundingClientRect().bottom - [...cards[0].querySelectorAll(".bone")].at(-1).getBoundingClientRect().bottom),
      railLeftFromPage: rail && Math.round(rail.getBoundingClientRect().left - page.left),
      shelfArrowsPossible: !!document.querySelector("#loading .shelf-wrap"),
    };
  })()`);
  out.error = await evaluate(`(async () => {
    const message = document.querySelector("#error .comments-message");
    const retry = document.querySelector("#error .comments-retry");
    retry.click();
    await new Promise((d) => setTimeout(d, 50));
    return { text: message.textContent, color: getComputedStyle(message).color, retry: retry.textContent,
      retrySize: Math.round(retry.getBoundingClientRect().width) + "x" + Math.round(retry.getBoundingClientRect().height),
      gap: Math.round(retry.getBoundingClientRect().top - message.getBoundingClientRect().bottom), retries: window.review.retries() };
  })()`);

  // Pagination: scroll the main row to the end until every page is in.
  out.pagination = await evaluate(`(async () => {
    const row = document.querySelector("#section .shelf-scroll");
    const steps = [];
    for (let i = 0; i < 8; i++) {
      row.scrollLeft = row.scrollWidth;
      row.dispatchEvent(new Event("scroll"));
      await new Promise((d) => setTimeout(d, 60));
      const loadingCard = row.querySelector(".loading-card");
      steps.push({ items: row.children.length, loadingCard: !!loadingCard, loadingCardSize: loadingCard ? Math.round(loadingCard.getBoundingClientRect().width) + "x" + Math.round(loadingCard.getBoundingClientRect().height) : null });
      await new Promise((d) => setTimeout(d, 400));
    }
    return { loadMoreCalls: window.review.loadMoreCalls, finalCards: row.querySelectorAll(".comment-card").length, steps };
  })()`);
  await evaluate(`(document.querySelector("#section .shelf-scroll").scrollLeft = 0, 0)`);

  // Open the sheet on the spoiler review (index 4) and read its texts.
  await evaluate(`(document.querySelectorAll("#section .comment-card")[4].click(), new Promise((d) => setTimeout(d, 500)))`);
  out.sheet = await evaluate(`(() => {
    const sheet = document.querySelector(".comment-sheet");
    if (!sheet) return null;
    const footer = [...sheet.querySelectorAll(".sheet-footer span")].map((s) => s.textContent.trim());
    const spoiler = sheet.querySelector(".spoiler-text-btn");
    const count = sheet.querySelector(".pager-count");
    return {
      footer,
      spoilerText: spoiler?.textContent.trim() ?? null,
      spoilerColor: spoiler ? getComputedStyle(spoiler).color : null,
      countColor: getComputedStyle(count).color,
      countWeight: getComputedStyle(count).fontWeight,
      pagerBg: getComputedStyle(sheet.querySelector(".pager-btn")).backgroundColor,
    };
  })()`);
  if (screenshot) {
    const shot = await send("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: 1400, height: 1000, scale: 1 } });
    writeFileSync(screenshot.replace(/\.png$/, "-sheet.png"), Buffer.from(shot.result.data, "base64"));
  }
  console.log(JSON.stringify(out, null, 2));
  ws.close();
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
