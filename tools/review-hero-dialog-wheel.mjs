// Shared probe for the hero stretch scope (review RHS-01, 2026-12-18), used by
// `review-home-chromium.mjs` and `review-details-chromium.mjs`. Upstream attaches the hero stretch
// to the Home/Details `LazyColumn` only: a dialog or panel drawn above it is a separate Compose layer
// whose wheel events never reach that list. The probe opens a scrollable dialog (a fixed
// `role="dialog"` layer with a long list scrolled down), sends real wheel-up notches over it through
// CDP and records the list's scroll, the hero height and the page scroll.

/** Expression that inserts the dialog. `inside` puts it in `insideSelector` instead of `body`. */
export function insertDialogExpression({ inside = null, modal = true } = {}) {
  return `(() => {
    const host = ${inside ? `document.querySelector(${JSON.stringify(inside)})` : "document.body"};
    const dialog = document.createElement("div");
    ${modal ? `dialog.setAttribute("role", "dialog"); dialog.setAttribute("aria-modal", "true");` : ""}
    dialog.className = "review-wheel-dialog";
    dialog.style.cssText = "position:fixed;top:60px;right:60px;width:520px;height:600px;z-index:9999;display:flex;flex-direction:column;background:#222";
    const list = document.createElement("div");
    list.className = "review-wheel-list";
    list.style.cssText = "flex:1;min-height:0;overflow-y:auto";
    for (let i = 0; i < 60; i += 1) {
      const row = document.createElement("div");
      row.textContent = "Row " + i;
      row.style.cssText = "height:60px;color:#fff";
      list.appendChild(row);
    }
    dialog.appendChild(list);
    host.appendChild(dialog);
    list.scrollTop = 900;
    return list.scrollTop;
  })()`;
}

/** Sends `notches` wheel-up notches over the dialog and returns what changed. */
export async function wheelOverDialog(send, sleep, { heroSelector, notches = 4, intervalMs = 30 }) {
  await send("Runtime.evaluate", {
    expression: `(() => {
      const hero = document.querySelector(${JSON.stringify(heroSelector)});
      const probe = { startH: hero ? hero.getBoundingClientRect().height : 0, peakH: 0, maxScrollY: window.scrollY, prevented: 0 };
      probe.peakH = probe.startH;
      window.__dialogProbe = probe;
      window.addEventListener("wheel", (event) => { if (event.defaultPrevented) probe.prevented += 1; });
      const sample = () => {
        if (window.__dialogProbe !== probe) return;
        const h = hero ? hero.getBoundingClientRect().height : 0;
        if (h > probe.peakH) probe.peakH = h;
        probe.maxScrollY = Math.max(probe.maxScrollY, window.scrollY);
        probe.raf = requestAnimationFrame(sample);
      };
      probe.raf = requestAnimationFrame(sample);
    })()`,
  });
  const box = await send("Runtime.evaluate", {
    expression: `(() => { const r = document.querySelector(".review-wheel-list").getBoundingClientRect();
      return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2), start: document.querySelector(".review-wheel-list").scrollTop }; })()`,
    returnByValue: true,
  });
  const { x, y, start } = box.result.result.value;
  for (let i = 0; i < notches; i += 1) {
    await send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: 0, deltaY: -100, pointerType: "mouse" });
    await sleep(intervalMs);
  }
  await sleep(700);
  const reply = await send("Runtime.evaluate", {
    expression: `(() => {
      const probe = window.__dialogProbe;
      cancelAnimationFrame(probe.raf);
      window.__dialogProbe = null;
      return { listStart: ${start}, listEnd: document.querySelector(".review-wheel-list").scrollTop,
        heroStartH: Math.round(probe.startH), heroPeakH: Math.round(probe.peakH),
        scrollY: window.scrollY, maxScrollY: probe.maxScrollY, prevented: probe.prevented };
    })()`,
    returnByValue: true,
  });
  return { ...reply.result.result.value, notches };
}

/** The checks of one dialog probe. */
export function dialogWheelChecks(label, probe) {
  const scrolled = probe ? probe.listStart - probe.listEnd : 0;
  return [
    [`${label}: every wheel-up notch scrolls the dialog list (${scrolled} px)`, Boolean(probe) && scrolled >= probe.notches * 80],
    [`${label}: no wheel event over the dialog is cancelled`, Boolean(probe) && probe.prevented === 0],
    [`${label}: the hero behind the dialog does not stretch`, Boolean(probe) && probe.heroPeakH === probe.heroStartH],
    [`${label}: the page stays at the top`, Boolean(probe) && probe.scrollY === 0 && probe.maxScrollY === 0],
  ];
}

/** Control: wheel-up notches over the page's own hero (no dialog) still stretch it. */
export async function wheelOverHero(send, sleep, { heroSelector, notches = 4, intervalMs = 30 }) {
  const box = await send("Runtime.evaluate", {
    expression: `(() => { const r = document.querySelector(${JSON.stringify(heroSelector)}).getBoundingClientRect();
      return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2), h: r.height }; })()`,
    returnByValue: true,
  });
  const { x, y, h } = box.result.result.value;
  for (let i = 0; i < notches; i += 1) {
    await send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: 0, deltaY: -100, pointerType: "mouse" });
    await sleep(intervalMs);
  }
  const during = await send("Runtime.evaluate", {
    expression: `({ h: document.querySelector(${JSON.stringify(heroSelector)}).getBoundingClientRect().height, scrollY: window.scrollY })`,
    returnByValue: true,
  });
  await sleep(900);
  const after = await send("Runtime.evaluate", {
    expression: `({ h: document.querySelector(${JSON.stringify(heroSelector)}).getBoundingClientRect().height, scrollY: window.scrollY })`,
    returnByValue: true,
  });
  return { startH: Math.round(h), duringH: Math.round(during.result.result.value.h), afterH: Math.round(after.result.result.value.h),
    scrollY: after.result.result.value.scrollY };
}

export function heroWheelChecks(label, probe) {
  return [
    [`${label}: wheel up over the page's own hero stretches it`, Boolean(probe) && probe.duringH > probe.startH],
    [`${label}: it springs back and the page stays at the top`, Boolean(probe) && probe.afterH === probe.startH && probe.scrollY === 0],
  ];
}
