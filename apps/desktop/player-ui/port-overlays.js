// Port-owned overlays for host state that upstream renders in Compose (P2pLoadingStatus).
// Loaded by PlayerUiServer after controls.js; controls.html/js stay byte-identical upstream.
(() => {
  const root = document.getElementById("root");
  if (!root) return;

  const overlay = document.createElement("div");
  overlay.className = "p2p-rebuffer";
  overlay.id = "portP2pRebuffer";
  overlay.setAttribute("role", "status");
  overlay.setAttribute("aria-live", "polite");
  overlay.hidden = true;
  const message = document.createElement("span");
  message.className = "p2p-rebuffer-message";
  message.id = "portP2pRebufferMessage";
  message.hidden = true;
  const track = document.createElement("div");
  track.className = "p2p-rebuffer-track";
  track.id = "portP2pRebufferTrack";
  track.hidden = true;
  const bar = document.createElement("div");
  bar.className = "p2p-rebuffer-bar";
  bar.id = "portP2pRebufferBar";
  track.appendChild(bar);
  overlay.append(message, track);
  const playbackError = document.getElementById("playbackError");
  if (playbackError && playbackError.parentNode === root) root.insertBefore(overlay, playbackError);
  else root.appendChild(overlay);

  let state = {};
  const renderP2pRebuffer = (suppress) => {
    const messageText = String(state.p2pRebufferMessage || "").trim();
    const rawProgress = state.p2pRebufferProgress;
    const hasProgress =
      rawProgress !== null && rawProgress !== undefined && Number.isFinite(Number(rawProgress));
    const visible = !suppress && Boolean(messageText || hasProgress);
    overlay.hidden = !visible;
    message.hidden = !messageText;
    message.textContent = messageText;
    track.hidden = !hasProgress;
    const progress = hasProgress ? Math.min(1, Math.max(0, Number(rawProgress))) : 0;
    bar.style.width = `${progress * 200}px`;
  };

  const original = window.playerControls;
  if (typeof original !== "function") return;
  window.playerControls = (nextState) => {
    if (nextState && typeof nextState === "object") state = { ...state, ...nextState };
    const result = original(nextState);
    renderP2pRebuffer(root.classList.contains("error-active"));
    return result;
  };
})();
