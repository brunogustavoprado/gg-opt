(() => {
  const hasTauri = Boolean(window.__TAURI__ && window.__TAURI__.core);
  const invoke = async (cmd, args = {}) => {
    if (!hasTauri) return null;
    return window.__TAURI__.core.invoke(cmd, args);
  };
  const currentWin = () =>
    window.__TAURI__ && window.__TAURI__.window
      ? window.__TAURI__.window.getCurrentWindow()
      : null;

  // ---------------- Crisp Inline SVG Icon Library (ZERO Emojis) ----------------
  const SVG = {
    search: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>`,
    grid: `<svg viewBox="0 0 24 24" fill="currentColor"><rect x="3" y="3" width="8" height="8" rx="2"/><rect x="13" y="3" width="8" height="8" rx="2"/><rect x="3" y="13" width="8" height="8" rx="2"/><rect x="13" y="13" width="8" height="8" rx="2"/></svg>`,
    steam: `<svg viewBox="0 0 24 24" fill="currentColor"><path d="M12 2a10 10 0 0 0-9.95 9.04l5.35 2.21a2.84 2.84 0 0 1 1.61-.49l2.4-3.48v-.05a3.79 3.79 0 1 1 3.79 3.79h-.09l-3.42 2.44a2.85 2.85 0 0 1-5.67.38l-3.82-1.58A10 10 0 1 0 12 2zm-3.68 15.1-1.22-.5a2.14 2.14 0 0 0 3.92.13 2.13 2.13 0 0 0-1.15-2.79l1.26.52a1.57 1.57 0 1 1-2.81 2.64zm6.88-5.34a2.53 2.53 0 1 0-2.53-2.53 2.53 2.53 0 0 0 2.53 2.53zm0-4.43a1.9 1.9 0 1 1-1.9 1.9 1.9 1.9 0 0 1 1.9-1.9z"/></svg>`,
    epic: `<svg viewBox="0 0 24 24" fill="currentColor"><path d="M5 3h14a1 1 0 0 1 1 1v13.5L12 21l-8-3.5V4a1 1 0 0 1 1-1zm3.2 4v9h6.4v-1.8H10.2v-1.9h3.9v-1.7h-3.9V8.8h4.3V7H8.2z"/></svg>`,
    xbox: `<svg viewBox="0 0 24 24" fill="currentColor"><path d="M12 2a10 10 0 1 0 10 10A10 10 0 0 0 12 2zm5.6 4.7a7.8 7.8 0 0 1 2.2 5.3c0 1.4-.4 2.8-1.1 3.9-.3-1.9-2.1-4.8-4.5-7 1.2-1 2.4-1.8 3.4-2.2zM12 4.2c1.5 0 2.9.4 4.1 1.2-1.2.4-2.6 1.2-4.1 2.4-1.5-1.2-2.9-2-4.1-2.4A7.7 7.7 0 0 1 12 4.2zM6.4 6.7c1 .4 2.2 1.2 3.4 2.2-2.4 2.2-4.2 5.1-4.5 7A7.8 7.8 0 0 1 6.4 6.7zM12 19.8a7.8 7.8 0 0 1-5-1.8c.5-2.1 2.5-4.9 5-6.9 2.5 2 4.5 4.8 5 6.9a7.8 7.8 0 0 1-5 1.8z"/></svg>`,
    star: `<svg viewBox="0 0 24 24" fill="currentColor"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>`,
    play: `<svg viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>`,
    pause: `<svg viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>`,
    refresh: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/></svg>`,
    plus: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>`,
    folder: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>`,
    bolt: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>`,
    cpu: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><line x1="9" y1="1" x2="9" y2="4"/><line x1="15" y1="1" x2="15" y2="4"/><line x1="9" y1="20" x2="9" y2="23"/><line x1="15" y1="20" x2="15" y2="23"/><line x1="20" y1="9" x2="23" y2="9"/><line x1="20" y1="14" x2="23" y2="14"/><line x1="1" y1="9" x2="4" y2="9"/><line x1="1" y1="14" x2="4" y2="14"/></svg>`,
    shield: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>`,
    trash: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M10 11v6"/><path d="M14 11v6"/></svg>`,
    sliders: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/><line x1="1" y1="14" x2="7" y2="14"/><line x1="9" y1="8" x2="15" y2="8"/><line x1="17" y1="16" x2="23" y2="16"/></svg>`,
    download: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>`,
    mic: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="23"/><line x1="8" y1="23" x2="16" y2="23"/></svg>`,
    headphones: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 18v-6a9 9 0 0 1 18 0v6"/><path d="M21 19a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3zM3 19a2 2 0 0 0 2 2h1a2 2 0 0 0 2-2v-3a2 2 0 0 0-2-2H3z"/></svg>`,
    phone: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7A2 2 0 0 1 22 16.92z"/></svg>`,
    clock: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/></svg>`,
    gamepad: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><line x1="6" y1="12" x2="10" y2="12"/><line x1="8" y1="10" x2="8" y2="14"/><line x1="15" y1="13" x2="15.01" y2="13"/><line x1="18" y1="11" x2="18.01" y2="11"/><rect x="2" y="6" width="20" height="12" rx="2"/></svg>`,
    globe: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>`,
    send: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="22" y1="2" x2="11" y2="13"/><polygon points="22 2 15 22 11 13 2 9 22 2"/></svg>`,
    copy: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>`,
    image: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="8.5" cy="8.5" r="1.5"/><polyline points="21 15 16 10 5 21"/></svg>`,
    trophy: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9H4.5a2.5 2.5 0 0 1 0-5H6"/><path d="M18 9h1.5a2.5 2.5 0 0 0 0-5H18"/><path d="M4 22h16"/><path d="M10 14.66V17c0 .55-.47.98-.97 1.21C7.85 18.75 7 20.24 7 22"/><path d="M14 14.66V17c0 .55.47.98.97 1.21C16.15 18.75 17 20.24 17 22"/><path d="M18 2H6v7a6 6 0 0 0 12 0V2Z"/></svg>`,
  };

  // ---------------- Reactive Client State ----------------
  const state = {
    activeTab: "gaming",
    overview: null,
    // Gaming
    games: [],
    gamesScanning: true,
    gameFilter: "all", // all | steam | epic | xbox | favorites
    gameSearch: "",
    coverCache: new Map(), // id -> dataURI | null
    // Optimization
    optSubtab: "dashboard",
    tweaks: [],
    tweakSearch: "",
    tweakCat: "Todas",
    exterminator: [],
    cleaner: [],
    gpuInfo: null,
    gpuDraft: { core: 0, mem: 0, power: 100, fan: 0 },
    snapshots: [],
    profileProgress: { running: false, done: 0, total: 0, current_name: "", logs: [] },
    // Speake
    speake: null,
    speakeSubtab: "chat", // chat | requests | audio
    selectedFriendId: null,
    speakeRec: null, // { recorder, stream, chunks, startedAt, timerId, friendId }
    speakeAudioEl: null,
    speakePlayingMsgId: null,
    lastSpeakeSig: "",
    // Shield
    shield: null,
    shieldSubtab: "overview", // overview | findings | quarantine
    // Green Games
    green: null,
    greenSubtab: "store", // store | achievements | downloads | sources
    greenSearch: "",
    greenSelectedId: null,
    greenPage: 0,
    greenCoverCache: new Map(),
    greenAch: null,
    greenAchFilter: "all", // all | unlocked | locked
    greenAchGameId: null,
    greenDlModalGameId: null,
  };

  const esc = (s) =>
    String(s ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");

  const fmtBytes = (b) => {
    if (!b || b <= 0) return "0 MB";
    const gb = b / (1024 * 1024 * 1024);
    if (gb >= 1) return `${gb.toFixed(2)} GB`;
    return `${(b / (1024 * 1024)).toFixed(1)} MB`;
  };

  const fmtSpeed = (bps) => {
    if (!bps || bps <= 0) return "0 KB/s";
    const mb = bps / (1024 * 1024);
    return mb >= 1 ? `${mb.toFixed(2)} MB/s` : `${Math.round(bps / 1024)} KB/s`;
  };

  const fmtDate = (iso) => {
    if (!iso || iso.length < 10) return "";
    const [y, m, d] = iso.slice(0, 10).split("-");
    return y && m && d ? `${d}/${m}/${y}` : iso;
  };

  const initialsOf = (title) => {
    const parts = String(title || "GG").trim().split(/\s+/).filter(Boolean);
    return parts.slice(0, 2).map((w) => w[0].toUpperCase()).join("") || "GG";
  };

  const fmtDuration = (secs) => {
    const s = Math.max(0, Math.round(secs || 0));
    const m = Math.floor(s / 60);
    const r = s % 60;
    return `${m}:${String(r).padStart(2, "0")}`;
  };

  const fmtEta = (secs) => {
    if (!secs || !Number.isFinite(secs) || secs <= 0) return "--";
    const s = Math.round(secs);
    if (s >= 3600) return `${Math.floor(s / 3600)}h ${String(Math.floor((s % 3600) / 60)).padStart(2, "0")}m`;
    if (s >= 60) return `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, "0")}s`;
    return `${s}s`;
  };

  const parseSizeText = (raw) => {
    const cleaned = String(raw || "").trim().replace(",", ".");
    const m = cleaned.match(/([\d.]+)\s*(tb|tib|gb|gib|mb|mib|kb|kib|b)?/i);
    if (!m) return 0;
    const v = parseFloat(m[1]);
    if (!Number.isFinite(v) || v <= 0) return 0;
    const u = (m[2] || "b").toUpperCase();
    const mult = u.startsWith("T") ? 1024 ** 4 : u.startsWith("G") ? 1024 ** 3 : u.startsWith("M") ? 1024 ** 2 : u.startsWith("K") ? 1024 : 1;
    return Math.round(v * mult);
  };

  function parseChatMedia(rawText) {
    if (!rawText || typeof rawText !== "string") return null;
    const trimmed = rawText.trim();
    if (!trimmed.startsWith("{") || !trimmed.includes('"__gg_media"')) return null;
    try {
      const obj = JSON.parse(trimmed);
      if (obj && (obj.__gg_media === "image" || obj.__gg_media === "audio") && typeof obj.data === "string") {
        return obj;
      }
    } catch (_) {}
    return null;
  }

  function blobToBase64(blob) {
    return new Promise((resolve, reject) => {
      const r = new FileReader();
      r.onload = () => {
        const res = String(r.result || "");
        const idx = res.indexOf(",");
        resolve(idx >= 0 ? res.slice(idx + 1) : res);
      };
      r.onerror = () => reject(new Error("Falha ao ler arquivo."));
      r.readAsDataURL(blob);
    });
  }

  function compressImageFile(file) {
    return new Promise((resolve, reject) => {
      const url = URL.createObjectURL(file);
      const img = new Image();
      img.onload = () => {
        try {
          const maxDim = 1280;
          let w = img.naturalWidth || img.width;
          let h = img.naturalHeight || img.height;
          if (w > maxDim || h > maxDim) {
            const scale = maxDim / Math.max(w, h);
            w = Math.max(1, Math.round(w * scale));
            h = Math.max(1, Math.round(h * scale));
          }
          const canvas = document.createElement("canvas");
          canvas.width = w;
          canvas.height = h;
          const ctx2d = canvas.getContext("2d");
          ctx2d.drawImage(img, 0, 0, w, h);
          const dataUrl = canvas.toDataURL("image/jpeg", 0.78);
          URL.revokeObjectURL(url);
          const b64 = dataUrl.split(",")[1] || "";
          resolve({ mime: "image/jpeg", dataB64: b64 });
        } catch (err) {
          URL.revokeObjectURL(url);
          reject(err);
        }
      };
      img.onerror = () => {
        URL.revokeObjectURL(url);
        reject(new Error("Arquivo não é uma imagem válida."));
      };
      img.src = url;
    });
  }

  function renderChatBubbleBody(m) {
    const media = parseChatMedia(m.text);
    if (!media) {
      return `<div style="white-space:pre-wrap;word-break:break-word;">${esc(m.text)}</div>`;
    }
    if (media.__gg_media === "image") {
      const mime = media.mime || "image/jpeg";
      const src = `data:${mime};base64,${media.data}`;
      return `
        <div class="chat-img-wrap" data-lightbox="${esc(m.id)}">
          <img class="chat-img" src="${src}" alt="Foto enviada no chat" />
        </div>
        ${media.caption ? `<div style="margin-top:6px;font-size:12px;">${esc(media.caption)}</div>` : ""}
      `;
    }
    const dur = fmtDuration(media.duration_s || 0);
    const isPlaying = state.speakePlayingMsgId === String(m.id);
    return `
      <div class="voice-msg-player" data-voice-wrap="${esc(m.id)}">
        <button class="voice-play-btn" data-vplay="${esc(m.id)}" title="${isPlaying ? "Pausar áudio" : "Ouvir mensagem de voz"}">
          ${isPlaying ? SVG.pause : SVG.play}
        </button>
        <div class="voice-prog-wrap">
          <div class="voice-prog-track"><div class="voice-prog-fill" data-vfill="${esc(m.id)}"></div></div>
          <div class="voice-meta"><span>Mensagem de Voz</span><span data-vtime="${esc(m.id)}">${dur}</span></div>
        </div>
      </div>
    `;
  }

  function stopActiveVoicePlayback() {
    if (state.speakeAudioEl) {
      state.speakeAudioEl.pause();
      state.speakeAudioEl = null;
    }
    state.speakePlayingMsgId = null;
  }

  function cancelVoiceRecording() {
    const rec = state.speakeRec;
    if (!rec) return;
    clearInterval(rec.timerId);
    rec.cancelled = true;
    try { if (rec.recorder.state !== "inactive") rec.recorder.stop(); } catch (_) {}
    rec.stream.getTracks().forEach((t) => t.stop());
    state.speakeRec = null;
  }

  function toast(msg, isError = false) {
    const root = document.getElementById("toast-container");
    const el = document.createElement("div");
    el.className = `toast${isError ? " error" : ""}`;
    el.textContent = msg;
    root.appendChild(el);
    setTimeout(() => el.remove(), 3800);
  }

  function playAchievementChime() {
    try {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return;
      const ctx = new AC();
      const now = ctx.currentTime;
      [587.33, 880.0].forEach((freq, i) => {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(freq, now + i * 0.11);
        gain.gain.setValueAtTime(0.0001, now + i * 0.11);
        gain.gain.exponentialRampToValueAtTime(0.09, now + i * 0.11 + 0.03);
        gain.gain.exponentialRampToValueAtTime(0.0001, now + i * 0.11 + 0.42);
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.start(now + i * 0.11);
        osc.stop(now + i * 0.11 + 0.45);
      });
      setTimeout(() => ctx.close().catch(() => {}), 900);
    } catch (_) {}
  }

  function showAchievementToast(t) {
    const root = document.getElementById("ach-toast-container");
    if (!root) return;
    playAchievementChime();
    const el = document.createElement("div");
    el.className = "ach-toast";
    const pctStr = t.global_pct > 0 ? ` · ${t.global_pct.toFixed(1)}% global` : "";
    el.innerHTML = `
      <div class="ach-toast-icon">${SVG.trophy}</div>
      <div style="min-width:0;flex:1;">
        <div class="ach-toast-eyebrow">Conquista Desbloqueada</div>
        <div class="ach-toast-title">${esc(t.display_name || t.api_name)}</div>
        <div class="ach-toast-sub">${esc(t.game_title || "Green Games")}${pctStr}</div>
      </div>
    `;
    root.appendChild(el);
    setTimeout(() => el.remove(), 6000);
  }

  function showModal(html, onBind, wide = false) {
    const root = document.getElementById("modal-root");
    root.innerHTML = `<div class="modal-box${wide ? " modal-wide" : ""}">${html}</div>`;
    root.classList.remove("hidden");
    root.onclick = (e) => {
      if (e.target === root) closeModal();
    };
    if (onBind) onBind(root);
  }

  function closeModal() {
    state.greenDlModalGameId = null;
    const root = document.getElementById("modal-root");
    root.classList.add("hidden");
    root.innerHTML = "";
  }

  // ---------------- Smooth Emerald SVG Wave Builder ----------------
  function buildWaveSvg(history) {
    let vals = Array.isArray(history) && history.length >= 6
      ? history.filter((v) => Number.isFinite(v))
      : [14.2, 14.5, 13.8, 15.6, 14.1, 14.9, 13.9, 14.8, 14.3, 14.6, 14.1, 14.4];
    if (vals.length > 36) vals = vals.slice(-36);
    const sorted = [...vals].sort((a, b) => a - b);
    const med = Math.max(sorted[Math.floor(sorted.length / 2)] || 16, 1);
    const minV = Math.max(0, med * 0.65);
    const maxV = Math.max(minV + 6, med * 1.45);
    const span = maxV - minV;
    const W = 240, H = 28;
    const pts = vals.map((v, i) => {
      const x = (i / Math.max(1, vals.length - 1)) * W;
      const norm = Math.max(0.14, Math.min(0.88, (v - minV) / span));
      const y = H - norm * H;
      return [x, y];
    });
    let d = `M ${pts[0][0].toFixed(1)} ${pts[0][1].toFixed(1)}`;
    for (let i = 1; i < pts.length; i++) {
      const [x0, y0] = pts[i - 1];
      const [x1, y1] = pts[i];
      const mx = ((x0 + x1) / 2).toFixed(1);
      d += ` Q ${x0.toFixed(1)} ${y0.toFixed(1)}, ${mx} ${((y0 + y1) / 2).toFixed(1)}`;
    }
    const last = pts[pts.length - 1];
    d += ` L ${last[0].toFixed(1)} ${last[1].toFixed(1)}`;
    const areaD = `${d} L ${W} ${H} L 0 ${H} Z`;
    return `<svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">
      <defs>
        <linearGradient id="ggWaveFill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#2dd4a0" stop-opacity="0.34"/>
          <stop offset="100%" stop-color="#2dd4a0" stop-opacity="0.0"/>
        </linearGradient>
      </defs>
      <path d="${areaD}" fill="url(#ggWaveFill)"/>
      <path d="${d}" fill="none" stroke="#2dd4a0" stroke-width="2" stroke-linecap="round" filter="drop-shadow(0 0 5px rgba(45,212,160,0.65))"/>
    </svg>`;
  }

  function platformBadgeHtml(platformKey) {
    if (platformKey === "steam") return `<div class="platform-badge steam" title="Steam">${SVG.steam}</div>`;
    if (platformKey === "xbox") return `<div class="platform-badge xbox" title="Xbox">${SVG.xbox}</div>`;
    if (platformKey === "epic") return `<div class="platform-badge epic" title="Epic Games">${SVG.epic}</div>`;
    if (platformKey === "green") return `<div class="platform-badge green" title="Green Games">${SVG.gamepad}</div>`;
    const ch = (platformKey || "G")[0].toUpperCase();
    return `<div class="platform-badge" title="${esc(platformKey)}"><span style="font-size:10px;font-weight:800">${esc(ch)}</span></div>`;
  }

  // ---------------- Live Telemetry Patch (Zero DOM Thrashing) ----------------
  function patchLiveTelemetry() {
    const ov = state.overview;
    if (!ov) return;
    const verEl = document.getElementById("tb-version");
    if (verEl) verEl.textContent = `v${ov.version}`;

    const hwEl = document.getElementById("sb-hardware");
    if (hwEl) {
      hwEl.textContent = `GPU: ${ov.gpu_name}  |  CPU: ${ov.cpu_name}  |  RAM: ${Math.round(ov.ram_total_gb)}GB  |  Drivers: Atualizados`;
    }
    const engEl = document.getElementById("sb-engine");
    if (engEl) {
      const right = ov.speake_latency_ms ? `Ping: ${ov.speake_latency_ms}ms` : `${ov.games_count} jogos`;
      engEl.textContent = `GG-OPT Engine Active · ${right}`;
    }

    // Patch Gaming Hero HUD live if currently visible
    const gpuEl = document.getElementById("hud-gpu");
    if (gpuEl) {
      gpuEl.innerHTML = `<span>${ov.gpu_load_pct}%</span><span>${ov.gpu_temp_c > 0 ? `${ov.gpu_temp_c}°C` : "--°C"}</span>`;
      const cpuEl = document.getElementById("hud-cpu");
      if (cpuEl) cpuEl.innerHTML = `<span>${Math.round(ov.cpu_pct)}%</span><span>${ov.cpu_cores}T</span>`;
      const ramEl = document.getElementById("hud-ram");
      if (ramEl) ramEl.textContent = `${ov.ram_used_gb.toFixed(1)} / ${Math.round(ov.ram_total_gb)} GB`;
      const fpsEl = document.getElementById("hud-fps");
      if (fpsEl) {
        fpsEl.innerHTML = `<span class="fps-num">${Math.round(ov.fps)}</span><span>1%: ${Math.round(ov.fps_1pct_low)}</span><span>${ov.frametime_ms.toFixed(1)}ms</span>`;
      }
      const waveEl = document.getElementById("hud-wave");
      if (waveEl) waveEl.innerHTML = buildWaveSvg(ov.frametime_history);
    }
  }

  // ============================================================================
  // RENDER TAB 1: GAMING HUB
  // ============================================================================
  function renderGaming(ws) {
    const ov = state.overview || {
      gpu_load_pct: 0, gpu_temp_c: 0, cpu_pct: 0, cpu_cores: 0,
      ram_used_gb: 0, ram_total_gb: 16, fps: 0, fps_1pct_low: 0, frametime_ms: 0,
      frametime_history: [], game_boost_active: false,
    };

    const q = state.gameSearch.trim().toLowerCase();
    const filtered = state.games.filter((g) => {
      if (state.gameFilter === "favorites" && !g.favorite) return false;
      if (["steam", "epic", "xbox", "green"].includes(state.gameFilter) && g.platform_key !== state.gameFilter) return false;
      if (q && !`${g.title} ${g.platform}`.toLowerCase().includes(q)) return false;
      return true;
    });

    ws.innerHTML = `
      <div class="gaming-page">
        <section class="gaming-hero">
          <img class="gaming-hero-bg" src="assets/gaming_hero_bg.jpg" alt="" draggable="false" />
          <div class="gaming-hero-vignette"></div>

          <div class="hero-hud-card">
            <div class="hud-row"><span class="hud-lbl-gpu">GPU</span><span class="hud-val" id="hud-gpu"><span>${ov.gpu_load_pct}%</span><span>${ov.gpu_temp_c > 0 ? `${ov.gpu_temp_c}°C` : "--°C"}</span></span></div>
            <div class="hud-row"><span class="hud-lbl-cpu">CPU</span><span class="hud-val" id="hud-cpu"><span>${Math.round(ov.cpu_pct)}%</span><span>${ov.cpu_cores}T</span></span></div>
            <div class="hud-row"><span class="hud-lbl-ram">RAM</span><span class="hud-val" id="hud-ram">${ov.ram_used_gb.toFixed(1)} / ${Math.round(ov.ram_total_gb)} GB</span></div>
            <div class="hud-row"><span class="hud-lbl-fps">FPS</span><span class="hud-val" id="hud-fps"><span class="fps-num">${Math.round(ov.fps)}</span><span>1%: ${Math.round(ov.fps_1pct_low)}</span><span>${ov.frametime_ms.toFixed(1)}ms</span></span></div>
            <div class="hud-wave-wrap" id="hud-wave">${buildWaveSvg(ov.frametime_history)}</div>
          </div>

          <div class="hero-corner-actions">
            <button class="glass-btn" id="btn-rescan-games" title="Reescanear jogos instalados">${SVG.refresh}<span>${state.gamesScanning ? "Escaneando..." : "Reescanear"}</span></button>
            <button class="glass-btn" id="btn-add-game" title="Adicionar jogo manualmente (.exe)">${SVG.plus}<span>Adicionar .exe</span></button>
          </div>
        </section>

        <section class="gaming-toolbar">
          <div class="search-box">
            ${SVG.search}
            <input id="gaming-search-input" type="text" placeholder="Buscar jogos ou recursos..." value="${esc(state.gameSearch)}" />
          </div>
          <div class="toolbar-right">
            <button class="perf-pill" id="btn-toggle-boost" title="Alternar Game Boost (Standby RAM + Timer 0.5ms)">
              <span class="perf-dot"></span>
              <span>Desempenho:</span>
              <strong>${ov.game_boost_active ? "TURBO" : "OTIMIZADO"}</strong>
            </button>
            <button class="filter-pill ${state.gameFilter === "all" ? "active" : ""}" data-gf="all">${SVG.grid}<span>Todos</span></button>
            <button class="filter-pill ${state.gameFilter === "steam" ? "active" : ""}" data-gf="steam">${SVG.steam}<span>Steam</span></button>
            <button class="filter-pill ${state.gameFilter === "epic" ? "active" : ""}" data-gf="epic">${SVG.epic}<span>Epic Games</span></button>
            <button class="filter-pill ${state.gameFilter === "xbox" ? "active" : ""}" data-gf="xbox">${SVG.xbox}<span>Xbox</span></button>
            <button class="filter-pill ${state.gameFilter === "green" ? "active" : ""}" data-gf="green">${SVG.gamepad}<span>Green Games</span></button>
            <button class="filter-pill ${state.gameFilter === "favorites" ? "active" : ""}" data-gf="favorites">${SVG.star}<span>Favoritos</span></button>
          </div>
        </section>

        <section class="gaming-grid-scroll">
          ${filtered.length === 0 ? `
            <div class="card" style="text-align:center;padding:42px 20px;">
              <div style="font-size:15px;font-weight:700;color:var(--text-primary);margin-bottom:6px;">
                ${state.gamesScanning ? "Escaneando bibliotecas Steam, Epic, Xbox, Riot, GOG e Ubisoft..." : "Nenhum jogo encontrado neste filtro"}
              </div>
              <div style="color:var(--text-muted);margin-bottom:16px;">Adicione um executável manualmente ou clique em Reescanear no topo.</div>
              <button class="btn btn-primary" id="btn-empty-add">${SVG.plus}<span>Adicionar jogo (.exe)</span></button>
            </div>
          ` : `
            <div class="gaming-grid">
              ${filtered.map((g) => {
                const cached = state.coverCache.get(g.id);
                return `
                  <article class="game-card" data-gid="${esc(g.id)}">
                    <div class="game-poster-wrap">
                      ${cached ? `<img class="game-poster-img" src="${cached}" alt="${esc(g.title)}" />` : `
                        <div class="game-poster-fallback" data-cover-slot="${esc(g.id)}">
                          <div class="game-poster-monogram">${esc(initialsOf(g.title))}</div>
                        </div>
                      `}
                      <button class="fav-btn ${g.favorite ? "active" : ""}" data-fav="${esc(g.id)}" title="Favoritar">${SVG.star}</button>
                      ${platformBadgeHtml(g.platform_key)}
                    </div>
                    <div class="game-card-body">
                      <div class="game-card-title" title="${esc(g.title)}">${esc(g.title)}</div>
                      <div class="game-card-sub">${esc(g.size_bytes > 0 ? g.size_label : g.platform)}${!g.has_exe ? ` · <span style="color:var(--amber);">Sem .exe</span>` : ""}</div>
                      <div class="game-card-footer">
                        <button class="btn-play-emerald" data-play="${esc(g.id)}">${SVG.play}<span>${g.has_exe ? "Jogar" : "Escolher .exe"}</span></button>
                        <button class="btn-manage-game" data-manage="${esc(g.id)}" title="Gerenciar jogo (Pasta, .exe, Excluir)">${SVG.sliders}</button>
                      </div>
                    </div>
                  </article>
                `;
              }).join("")}
            </div>
          `}
        </section>
      </div>
    `;

    // Bindings
    const searchEl = document.getElementById("gaming-search-input");
    if (searchEl) {
      searchEl.oninput = (e) => {
        state.gameSearch = e.target.value;
        renderWorkspace();
        const next = document.getElementById("gaming-search-input");
        if (next) { next.focus(); next.setSelectionRange(next.value.length, next.value.length); }
      };
    }

    ws.querySelectorAll("[data-gf]").forEach((btn) => {
      btn.onclick = () => {
        state.gameFilter = btn.dataset.gf;
        renderWorkspace();
      };
    });

    const boostBtn = document.getElementById("btn-toggle-boost");
    if (boostBtn) {
      boostBtn.onclick = async () => {
        const next = !(state.overview && state.overview.game_boost_active);
        await invoke("toggle_game_boost", { enabled: next });
        await refreshOverview();
        toast(next ? "Game Boost ativado (RAM Standby limpa + Timer 0.5ms)." : "Game Boost desativado.");
        renderWorkspace();
      };
    }

    const rescanBtn = document.getElementById("btn-rescan-games");
    if (rescanBtn) {
      rescanBtn.onclick = async () => {
        state.gamesScanning = true;
        renderWorkspace();
        await invoke("rescan_games");
        setTimeout(loadGames, 1400);
      };
    }

    const openAddModal = () => {
      showModal(`
        <h3 style="font-size:16px;font-weight:800;">Adicionar Jogo Manualmente</h3>
        <div>
          <label class="stat-label">Nome do Jogo</label>
          <input id="m-game-title" class="input-field" style="margin-top:6px" placeholder="Ex: Valorant" />
        </div>
        <div>
          <label class="stat-label">Caminho do Executável (.exe)</label>
          <input id="m-game-exe" class="input-field" style="margin-top:6px" placeholder="C:\\Games\\MeuJogo\\jogo.exe" />
        </div>
        <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:6px;">
          <button class="btn" id="m-cancel">Cancelar</button>
          <button class="btn btn-emerald" id="m-save">Adicionar</button>
        </div>
      `, () => {
        document.getElementById("m-cancel").onclick = closeModal;
        document.getElementById("m-save").onclick = async () => {
          const title = document.getElementById("m-game-title").value.trim();
          const exePath = document.getElementById("m-game-exe").value.trim();
          if (!exePath) return toast("Informe o caminho do executável .exe", true);
          try {
            await invoke("add_custom_game_cmd", { title: title || "Jogo Custom", exePath });
            closeModal();
            await loadGames();
            toast("Jogo adicionado à biblioteca.");
          } catch (e) { toast(String(e), true); }
        };
      });
    };

    const addBtn = document.getElementById("btn-add-game");
    if (addBtn) addBtn.onclick = openAddModal;
    const emptyAdd = document.getElementById("btn-empty-add");
    if (emptyAdd) emptyAdd.onclick = openAddModal;

    const openManageGameModal = (g) => {
      let confirmDelete = false;
      const renderModal = () => {
        showModal(`
          <div style="display:flex;justify-content:space-between;align-items:flex-start;gap:12px;">
            <div>
              <div style="display:flex;align-items:center;gap:8px;margin-bottom:4px;">
                <h3 style="font-size:17px;font-weight:800;">${esc(g.title)}</h3>
                <span class="pill-badge ${g.platform_key === "green" ? "ok" : "indigo"}">${esc(g.platform)}</span>
              </div>
              <div style="font-size:11.5px;font-family:var(--font-mono);color:var(--text-muted);word-break:break-all;">${esc(g.install_dir || "Pasta não informada")}</div>
            </div>
            <button class="btn" id="mg-close">Fechar</button>
          </div>

          <div class="card" style="padding:12px 14px;display:flex;justify-content:space-between;align-items:center;gap:12px;">
            <div>
              <div class="stat-label">Executável de Inicialização</div>
              <div style="font-size:12.5px;margin-top:4px;color:${g.has_exe ? "var(--emerald)" : "var(--amber)"};font-family:var(--font-mono);">
                ${g.exe_name ? esc(g.exe_name) : g.has_exe ? "Launcher da plataforma" : "Nenhum .exe vinculado"}
              </div>
            </div>
            <button class="btn btn-emerald" id="mg-pick-exe">${SVG.folder}<span>Selecionar .exe</span></button>
          </div>

          <div style="display:flex;gap:8px;flex-wrap:wrap;">
            ${g.install_dir ? `<button class="btn" id="mg-open-dir" style="flex:1;">${SVG.folder}<span>Abrir Local do Arquivo</span></button>` : ""}
            ${g.can_delete ? `<button class="btn btn-danger" id="mg-del-btn" style="flex:1;">${SVG.trash}<span>${confirmDelete ? "Confirmar Exclusão da Pasta" : "Excluir Pasta do Jogo"}</span></button>` : ""}
          </div>

          ${confirmDelete ? `
            <div class="space-check-banner err">
              <span>Tem certeza? Todos os arquivos dentro de <strong>${esc(g.install_dir)}</strong> serão apagados permanentemente.</span>
            </div>
          ` : ""}
        `, () => {
          document.getElementById("mg-close").onclick = closeModal;
          const openBtn = document.getElementById("mg-open-dir");
          if (openBtn) openBtn.onclick = () => invoke("open_folder_cmd", { path: g.install_dir });
          const pickBtn = document.getElementById("mg-pick-exe");
          if (pickBtn) pickBtn.onclick = async () => {
            const chosen = await invoke("pick_exe_file_cmd", { initialDir: g.install_dir || null });
            if (!chosen) return;
            try {
              const msg = await invoke("set_game_exe_cmd", { gameId: g.id, exePath: chosen });
              toast(msg || "Executável vinculado.");
              await loadGames();
              closeModal();
            } catch (err) { toast(String(err), true); }
          };
          const delBtn = document.getElementById("mg-del-btn");
          if (delBtn) delBtn.onclick = async () => {
            if (!confirmDelete) {
              confirmDelete = true;
              renderModal();
              return;
            }
            try {
              const msg = await invoke("delete_game_folder_cmd", { gameId: g.id });
              toast(msg || "Pasta do jogo excluída.");
              closeModal();
              await loadGames();
              await refreshGreen();
            } catch (err) { toast(String(err), true); }
          };
        }, true);
      };
      renderModal();
    };

    ws.querySelectorAll("[data-play]").forEach((btn) => {
      btn.onclick = async (e) => {
        e.stopPropagation();
        const g = state.games.find((x) => x.id === btn.dataset.play);
        if (g && !g.has_exe) {
          openManageGameModal(g);
          return;
        }
        try {
          const msg = await invoke("launch_game_boost", { gameId: btn.dataset.play });
          toast(msg || "Jogo iniciado com Game Boost.");
        } catch (err) { toast(String(err), true); }
      };
    });

    ws.querySelectorAll("[data-manage]").forEach((btn) => {
      btn.onclick = (e) => {
        e.stopPropagation();
        const g = state.games.find((x) => x.id === btn.dataset.manage);
        if (g) openManageGameModal(g);
      };
    });

    ws.querySelectorAll("[data-fav]").forEach((btn) => {
      btn.onclick = async (e) => {
        e.stopPropagation();
        const gid = btn.dataset.fav;
        const isFav = await invoke("toggle_favorite", { gameId: gid });
        const g = state.games.find((x) => x.id === gid);
        if (g) g.favorite = Boolean(isFav);
        renderWorkspace();
      };
    });

    // Lazy load covers for visible gaming cards
    filtered.forEach(async (g) => {
      if (state.coverCache.has(g.id)) return;
      const uri = await invoke("get_game_cover", {
        gameId: g.id,
        title: g.title,
        coverPath: g.cover_path || null,
      });
      if (uri) {
        state.coverCache.set(g.id, uri);
        const slot = ws.querySelector(`[data-cover-slot="${CSS.escape(g.id)}"]`);
        if (slot) {
          slot.outerHTML = `<img class="game-poster-img" src="${uri}" alt="${esc(g.title)}" />`;
        }
      }
    });
  }

  // ============================================================================
  // RENDER TAB 2: OTIMIZAÇÃO
  // ============================================================================
  function renderOptimization(ws) {
    const ov = state.overview || {};
    const appliedCount = state.tweaks.filter((t) => t.applied).length;
    const pp = state.profileProgress;

    let bodyHtml = "";
    if (state.optSubtab === "dashboard") {
      const pct = pp.total > 0 ? Math.round((pp.done / pp.total) * 100) : 0;
      const totalTweaks = state.tweaks.length || 100;
      const optScore = Math.round((appliedCount / Math.max(1, totalTweaks)) * 100);
      const circ = 2 * Math.PI * 44;
      const dashOff = circ * (1 - optScore / 100);
      bodyHtml = `
        <section class="cinema-hero">
          <div>
            <div class="hero-eyebrow">${SVG.bolt}<span>GG-OPT PERFORMANCE ENGINE · ${esc(ov.os_label || "Windows")}</span></div>
            <div class="hero-headline">Central de Otimização Nativa</div>
            <div class="hero-desc">Ajustes profundos de Kernel, Regedit, Rede TCP/UDP, DPC Latency e Debloat com snapshot automático e reversão segura em 1 clique.</div>
            <div style="display:flex;gap:10px;margin-top:16px;flex-wrap:wrap;">
              <button class="btn btn-emerald" id="btn-opt-boost">${SVG.bolt}<span>${ov.game_boost_active ? "Game Boost Ativo" : "Ativar Game Boost"}</span></button>
              <button class="btn" id="btn-create-rp">${SVG.shield}<span>Criar Ponto de Restauração</span></button>
              <span class="pill-badge ${ov.is_admin ? "ok" : "warn"}">${ov.is_admin ? "ADMINISTRADOR" : "MODO LEITURA"}</span>
            </div>
          </div>
          <div style="display:flex;align-items:center;gap:20px;">
            <div class="radial-gauge">
              <svg viewBox="0 0 100 100">
                <circle cx="50" cy="50" r="44" fill="none" stroke="rgba(255,255,255,0.08)" stroke-width="7"/>
                <circle cx="50" cy="50" r="44" fill="none" stroke="url(#optGrad)" stroke-width="7" stroke-linecap="round" stroke-dasharray="${circ.toFixed(1)}" stroke-dashoffset="${dashOff.toFixed(1)}"/>
                <defs><linearGradient id="optGrad" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#5e72ff"/><stop offset="100%" stop-color="#2dd4a0"/></linearGradient></defs>
              </svg>
              <div class="radial-gauge-val"><strong>${optScore}%</strong><span>Score</span></div>
            </div>
          </div>
        </section>

        <div class="grid-4">
          <div class="card"><div class="stat-label">CPU</div><div class="stat-value">${Math.round(ov.cpu_pct || 0)}%</div><div class="stat-sub">${esc(ov.cpu_name || "Detectando...")}</div></div>
          <div class="card"><div class="stat-label">Memória RAM</div><div class="stat-value">${(ov.ram_used_gb || 0).toFixed(1)} GB</div><div class="stat-sub">de ${Math.round(ov.ram_total_gb || 16)} GB instalados</div></div>
          <div class="card"><div class="stat-label">GPU</div><div class="stat-value">${ov.gpu_load_pct || 0}%</div><div class="stat-sub">${ov.gpu_temp_c ? `${ov.gpu_temp_c}°C · ` : ""}${esc(ov.gpu_name || "Detectando...")}</div></div>
          <div class="card card-emerald"><div class="stat-label">Tweaks Ativos</div><div class="stat-value" style="color:var(--emerald)">${appliedCount}/${totalTweaks}</div><div class="stat-sub">Otimizações aplicadas</div></div>
        </div>

        ${pp.running || pp.logs.length > 0 ? `
          <div class="card card-accent">
            <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;">
              <strong>Perfil ${esc(pp.tier)} — ${pp.running ? esc(pp.current_name) : "Finalizado"}</strong>
              <span class="pill-badge ${pp.running ? "indigo" : "ok"}">${pp.done}/${pp.total} (${pct}%) · OK: ${pp.succeeded}</span>
            </div>
            <div class="progress-track"><div class="progress-fill" style="width:${pct}%"></div></div>
            ${pp.logs.length ? `<div style="margin-top:10px;max-height:130px;overflow-y:auto;font-family:var(--font-mono);font-size:11px;color:var(--text-secondary);background:var(--bg-inset);padding:10px;border-radius:8px;">${pp.logs.slice(-25).map(esc).join("<br>")}</div>` : ""}
          </div>
        ` : ""}

        <div class="grid-3">
          <div class="profile-card">
            <div>
              <span class="pill-badge ok">SEGURO · REVERSÍVEL</span>
              <h3 style="margin:10px 0 6px;font-size:17px;font-weight:800;">Perfil Safe</h3>
              <ul class="profile-bullets">
                <li>Telemetria e diagnósticos silenciosos desativados</li>
                <li>Plano de energia Alto Desempenho</li>
                <li>Zero impacto em apps ou recursos do Windows</li>
              </ul>
            </div>
            <button class="btn btn-emerald" style="width:100%" data-profile="safe">Aplicar Perfil Safe</button>
          </div>
          <div class="profile-card tier-gamer">
            <div>
              <span class="pill-badge indigo">RECOMENDADO · FPS</span>
              <h3 style="margin:10px 0 6px;font-size:17px;font-weight:800;">Perfil Competitivo</h3>
              <ul class="profile-bullets">
                <li>Prioridade de GPU/CPU & MMCSS para jogos</li>
                <li>Rede TCP/UDP de baixa latência (Nagle Off)</li>
                <li>Input lag mínimo, mouse 1:1 e kernel afinado</li>
              </ul>
            </div>
            <button class="btn btn-primary" style="width:100%" data-profile="gamer">Aplicar Competitivo</button>
          </div>
          <div class="profile-card tier-extreme">
            <div>
              <span class="pill-badge danger">AVANÇADO · MÁXIMO</span>
              <h3 style="margin:10px 0 6px;font-size:17px;font-weight:800;">Perfil Extreme</h3>
              <ul class="profile-bullets">
                <li>Debloat completo + serviços ociosos desativados</li>
                <li>Regedit profundo de kernel, I/O e memória</li>
                <li>Latência mínima absoluta para e-sports</li>
              </ul>
            </div>
            <button class="btn btn-danger" style="width:100%" data-profile="extreme">Aplicar Extreme</button>
          </div>
        </div>
      `;
    } else if (state.optSubtab === "catalog") {
      const q = state.tweakSearch.trim().toLowerCase();
      const cats = ["Todas", ...Array.from(new Set(state.tweaks.map((t) => t.category)))];
      const list = state.tweaks.filter((t) => {
        if (state.tweakCat !== "Todas" && t.category !== state.tweakCat) return false;
        return !q || `${t.name} ${t.summary} ${t.category}`.toLowerCase().includes(q);
      });
      bodyHtml = `
        <div class="page-header">
          <div class="page-title-group">
            <div class="page-icon">${SVG.sliders}</div>
            <div><div class="page-title">Catálogo de Otimizações (${list.length})</div><div class="page-subtitle">Ative ou reverta individualmente cada ajuste nativo do Windows.</div></div>
          </div>
          <div class="search-box" style="width:260px">${SVG.search}<input id="tweak-search" placeholder="Filtrar tweak..." value="${esc(state.tweakSearch)}" /></div>
        </div>
        <div class="cat-pills-row">
          ${cats.map((c) => `<button class="cat-pill ${state.tweakCat === c ? "active" : ""}" data-tcat="${esc(c)}">${esc(c)}</button>`).join("")}
        </div>
        <div>
          ${list.map((t) => `
            <div class="list-row">
              <div style="min-width:0;flex:1;">
                <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
                  <span style="font-family:var(--font-mono);color:var(--text-muted);font-size:11px;">#${String(t.number).padStart(2, "0")}</span>
                  <strong style="font-size:13px;">${esc(t.name)}</strong>
                  <span class="pill-badge">${esc(t.category)}</span>
                  <span class="pill-badge ${t.applied ? "ok" : ""}">${esc(t.state)}</span>
                </div>
                <div style="color:var(--text-muted);font-size:11.5px;margin-top:3px;">${esc(t.summary)}</div>
              </div>
              <div style="display:flex;gap:6px;">
                ${t.applied
                  ? `<button class="btn" data-revert="${esc(t.id)}">Reverter</button>`
                  : `<button class="btn btn-primary" data-apply="${esc(t.id)}">Aplicar</button>`}
              </div>
            </div>
          `).join("")}
        </div>
      `;
    } else if (state.optSubtab === "exterminator") {
      bodyHtml = `
        <div class="page-header">
          <div class="page-title-group">
            <div class="page-icon">${SVG.shield}</div>
            <div><div class="page-title">Exterminador de Processos (IFEO)</div><div class="page-subtitle">Bloqueie permanentemente bloatwares e atualizadores em segundo plano.</div></div>
          </div>
        </div>
        <div>
          ${state.exterminator.map((x) => `
            <div class="list-row">
              <div>
                <strong>${esc(x.name)}</strong> <span style="font-family:var(--font-mono);color:var(--text-muted);font-size:11px;">${esc(x.exe)}</span>
                <div style="color:var(--text-muted);font-size:11.5px;margin-top:2px;">${esc(x.impact)}</div>
              </div>
              <div class="switch ${x.blocked ? "on" : ""}" data-ifeo="${esc(x.exe)}" data-blocked="${x.blocked ? "1" : "0"}"></div>
            </div>
          `).join("")}
        </div>
      `;
    } else if (state.optSubtab === "cleaner") {
      const totalBytes = state.cleaner.reduce((acc, c) => acc + (c.bytes || 0), 0);
      bodyHtml = `
        <div class="page-header">
          <div class="page-title-group">
            <div class="page-icon green">${SVG.trash}</div>
            <div><div class="page-title">Limpeza Profunda</div><div class="page-subtitle">Temporários do Windows, caches de shader DirectX/NVIDIA/AMD e dumps.</div></div>
          </div>
          <div style="display:flex;gap:8px;">
            <button class="btn" id="btn-scan-clean">${SVG.refresh}<span>Escanear</span></button>
            <button class="btn btn-emerald" id="btn-run-clean">${SVG.trash}<span>Limpar Tudo (${fmtBytes(totalBytes)})</span></button>
          </div>
        </div>
        <div class="grid-2">
          ${state.cleaner.map((c) => `
            <div class="card">
              <div class="stat-label">${esc(c.label)}</div>
              <div class="stat-value" style="font-size:20px;color:var(--emerald)">${fmtBytes(c.bytes)}</div>
              <div class="stat-sub">${c.files} arquivos</div>
            </div>
          `).join("")}
        </div>
      `;
    } else if (state.optSubtab === "gpu") {
      const g = state.gpuInfo || { name: ov.gpu_name || "GPU", min_core: -200, max_core: 250, min_mem: -500, max_mem: 1000, temp_c: 0, clock_mhz: 0, fan_pct: 0, power_w: 0 };
      bodyHtml = `
        <div class="page-header">
          <div class="page-title-group">
            <div class="page-icon">${SVG.cpu}</div>
            <div><div class="page-title">GPU Tuner & Overclock</div><div class="page-subtitle">${esc(g.name)} · ${g.temp_c}°C · ${g.clock_mhz} MHz · ${Math.round(g.power_w || 0)}W</div></div>
          </div>
          <button class="btn btn-danger" id="btn-gpu-reset">Restaurar Stock</button>
        </div>
        <div class="card" style="display:flex;flex-direction:column;gap:14px;">
          <div><div style="display:flex;justify-content:space-between;"><span>Core Clock Offset</span><strong id="lbl-core">${state.gpuDraft.core} MHz</strong></div><input type="range" id="sl-core" min="${g.min_core}" max="${g.max_core}" value="${state.gpuDraft.core}" style="width:100%" /></div>
          <div><div style="display:flex;justify-content:space-between;"><span>Memory Clock Offset</span><strong id="lbl-mem">${state.gpuDraft.mem} MHz</strong></div><input type="range" id="sl-mem" min="${g.min_mem}" max="${g.max_mem}" value="${state.gpuDraft.mem}" style="width:100%" /></div>
          <div><div style="display:flex;justify-content:space-between;"><span>Power Limit</span><strong id="lbl-pwr">${state.gpuDraft.power}%</strong></div><input type="range" id="sl-pwr" min="60" max="120" value="${state.gpuDraft.power}" style="width:100%" /></div>
          <div><div style="display:flex;justify-content:space-between;"><span>Fan Speed (0 = Auto)</span><strong id="lbl-fan">${state.gpuDraft.fan}%</strong></div><input type="range" id="sl-fan" min="0" max="100" value="${state.gpuDraft.fan}" style="width:100%" /></div>
          <div style="display:flex;justify-content:flex-end;"><button class="btn btn-emerald" id="btn-gpu-apply">Aplicar Overclock</button></div>
        </div>
      `;
    } else {
      bodyHtml = `
        <div class="page-header">
          <div class="page-title-group">
            <div class="page-icon">${SVG.clock}</div>
            <div><div class="page-title">Snapshots & Restauração</div><div class="page-subtitle">Backups automáticos criados antes das otimizações.</div></div>
          </div>
          <button class="btn btn-primary" id="btn-create-rp2">Criar Ponto de Restauração</button>
        </div>
        <div>
          ${state.snapshots.length === 0 ? `<div class="card" style="color:var(--text-muted)">Nenhum snapshot salvo ainda.</div>` : state.snapshots.map((s) => `
            <div class="list-row">
              <div><strong>${esc(s.label)}</strong><div style="font-size:11px;color:var(--text-muted)">${esc(s.created_at)} · ${s.items} itens</div></div>
              <span class="pill-badge ok">Salvo</span>
            </div>
          `).join("")}
        </div>
      `;
    }

    ws.innerHTML = `
      <div class="split-layout">
        <aside class="side-nav">
          <div class="side-group-title">Otimização</div>
          <button class="side-item ${state.optSubtab === "dashboard" ? "active" : ""}" data-opt="dashboard">${SVG.bolt}<span>Dashboard & Perfis</span></button>
          <button class="side-item ${state.optSubtab === "catalog" ? "active" : ""}" data-opt="catalog">${SVG.sliders}<span>Catálogo Tweaks</span><span class="side-badge">${state.tweaks.length || 100}</span></button>
          <button class="side-item ${state.optSubtab === "exterminator" ? "active" : ""}" data-opt="exterminator">${SVG.shield}<span>Exterminador</span></button>
          <button class="side-item ${state.optSubtab === "cleaner" ? "active" : ""}" data-opt="cleaner">${SVG.trash}<span>Limpeza</span></button>
          <button class="side-item ${state.optSubtab === "gpu" ? "active" : ""}" data-opt="gpu">${SVG.cpu}<span>GPU Tuner</span></button>
          <button class="side-item ${state.optSubtab === "snapshots" ? "active" : ""}" data-opt="snapshots">${SVG.clock}<span>Snapshots</span></button>
        </aside>
        <div class="main-scroll">${bodyHtml}</div>
      </div>
    `;

    ws.querySelectorAll("[data-opt]").forEach((b) => {
      b.onclick = async () => {
        state.optSubtab = b.dataset.opt;
        await loadOptSubtabData();
        renderWorkspace();
      };
    });

    ws.querySelectorAll("[data-profile]").forEach((b) => {
      b.onclick = async () => {
        try {
          await invoke("apply_profile_cmd", { tier: b.dataset.profile });
          toast("Aplicando perfil de otimização...");
          pollProfileProgress();
        } catch (e) { toast(String(e), true); }
      };
    });

    const optBoost = document.getElementById("btn-opt-boost");
    if (optBoost) {
      optBoost.onclick = async () => {
        const next = !(state.overview && state.overview.game_boost_active);
        await invoke("toggle_game_boost", { enabled: next });
        await refreshOverview();
        toast(next ? "Game Boost ativado." : "Game Boost desativado.");
        renderWorkspace();
      };
    }

    ws.querySelectorAll("[data-tcat]").forEach((b) => {
      b.onclick = () => { state.tweakCat = b.dataset.tcat; renderWorkspace(); };
    });

    const rpBtn = document.getElementById("btn-create-rp") || document.getElementById("btn-create-rp2");
    if (rpBtn) {
      rpBtn.onclick = async () => {
        try { toast(await invoke("create_restore_point_cmd")); } catch (e) { toast(String(e), true); }
      };
    }

    const tSearch = document.getElementById("tweak-search");
    if (tSearch) {
      tSearch.oninput = (e) => {
        state.tweakSearch = e.target.value;
        renderWorkspace();
        const el = document.getElementById("tweak-search");
        if (el) { el.focus(); el.setSelectionRange(el.value.length, el.value.length); }
      };
    }

    ws.querySelectorAll("[data-apply]").forEach((b) => {
      b.onclick = async () => {
        try {
          toast(await invoke("apply_single_tweak", { tweakId: b.dataset.apply }));
          state.tweaks = (await invoke("list_tweaks")) || [];
          renderWorkspace();
        } catch (e) { toast(String(e), true); }
      };
    });

    ws.querySelectorAll("[data-revert]").forEach((b) => {
      b.onclick = async () => {
        try {
          toast(await invoke("revert_single_tweak", { tweakId: b.dataset.revert }));
          state.tweaks = (await invoke("list_tweaks")) || [];
          renderWorkspace();
        } catch (e) { toast(String(e), true); }
      };
    });

    ws.querySelectorAll("[data-ifeo]").forEach((sw) => {
      sw.onclick = async () => {
        const block = sw.dataset.blocked !== "1";
        try {
          await invoke("toggle_exterminator_cmd", { exe: sw.dataset.ifeo, block });
          state.exterminator = (await invoke("list_exterminator")) || [];
          renderWorkspace();
        } catch (e) { toast(String(e), true); }
      };
    });

    const scanClean = document.getElementById("btn-scan-clean");
    if (scanClean) scanClean.onclick = async () => { state.cleaner = (await invoke("scan_cleaner_cmd")) || []; renderWorkspace(); };
    const runClean = document.getElementById("btn-run-clean");
    if (runClean) runClean.onclick = async () => {
      const r = await invoke("run_cleaner_cmd");
      if (r) toast(`Limpeza concluída: ${r.deleted_files} arquivos (${fmtBytes(r.freed_bytes)} liberados).`);
      state.cleaner = (await invoke("scan_cleaner_cmd")) || [];
      renderWorkspace();
    };

    const slCore = document.getElementById("sl-core");
    if (slCore) {
      slCore.oninput = (e) => { state.gpuDraft.core = +e.target.value; document.getElementById("lbl-core").textContent = `${state.gpuDraft.core} MHz`; };
      document.getElementById("sl-mem").oninput = (e) => { state.gpuDraft.mem = +e.target.value; document.getElementById("lbl-mem").textContent = `${state.gpuDraft.mem} MHz`; };
      document.getElementById("sl-pwr").oninput = (e) => { state.gpuDraft.power = +e.target.value; document.getElementById("lbl-pwr").textContent = `${state.gpuDraft.power}%`; };
      document.getElementById("sl-fan").oninput = (e) => { state.gpuDraft.fan = +e.target.value; document.getElementById("lbl-fan").textContent = `${state.gpuDraft.fan}%`; };
      document.getElementById("btn-gpu-apply").onclick = async () => {
        try {
          toast(await invoke("apply_gpu_oc_cmd", { coreMhz: state.gpuDraft.core, memMhz: state.gpuDraft.mem, powerPct: state.gpuDraft.power, fanPct: state.gpuDraft.fan }));
        } catch (e) { toast(String(e), true); }
      };
      document.getElementById("btn-gpu-reset").onclick = async () => {
        try {
          toast(await invoke("reset_gpu_oc_cmd"));
          state.gpuDraft = { core: 0, mem: 0, power: 100, fan: 0 };
          renderWorkspace();
        } catch (e) { toast(String(e), true); }
      };
    }
  }

  // ============================================================================
  // RENDER TAB 3: SPEAKE
  // ============================================================================
  function renderSpeake(ws) {
    const sp = state.speake || {
      display_name: "Jogador", user_tag: "jogador#0000", connected: false, friends: [], requests: [],
      call: { kind: "idle" }, input_devices: [], output_devices: [], noise_suppression: "Medium", vad_threshold_db: -48,
    };
    const activeFriend = sp.friends.find((f) => f.id === state.selectedFriendId) || sp.friends[0] || null;
    if (activeFriend && !state.selectedFriendId) state.selectedFriendId = activeFriend.id;
    const incomingReqs = (sp.requests || []).filter((r) => r.incoming);

    let mainHtml = "";
    if (state.speakeSubtab === "requests") {
      mainHtml = `
        <div class="main-scroll">
          <div class="page-header">
            <div class="page-title-group"><div class="page-icon">${SVG.plus}</div><div><div class="page-title">Pedidos de Amizade</div><div class="page-subtitle">Adicione amigos pela tag permanente vinculada ao HWID.</div></div></div>
          </div>
          <div class="card" style="display:flex;gap:10px;">
            <input id="sp-add-name" class="input-field" style="max-width:200px" placeholder="Apelido" />
            <input id="sp-add-tag" class="input-field" placeholder="Tag do amigo (ex: amigo#4821)" />
            <button class="btn btn-emerald" id="btn-sp-add">Enviar Pedido</button>
          </div>
          ${incomingReqs.length === 0 ? `<div class="card" style="color:var(--text-muted)">Nenhum pedido pendente.</div>` : incomingReqs.map((r) => `
            <div class="list-row">
              <div><strong>${esc(r.name)}</strong> <span style="color:var(--text-muted);font-family:var(--font-mono)">${esc(r.tag)}</span></div>
              <div style="display:flex;gap:8px;">
                <button class="btn btn-emerald" data-acc="${esc(r.tag)}">Aceitar</button>
                <button class="btn btn-danger" data-dec="${esc(r.tag)}">Recusar</button>
              </div>
            </div>
          `).join("")}
        </div>
      `;
    } else if (state.speakeSubtab === "audio") {
      mainHtml = `
        <div class="main-scroll">
          <div class="page-header">
            <div class="page-title-group"><div class="page-icon">${SVG.sliders}</div><div><div class="page-title">Voz & DSP Speake</div><div class="page-subtitle">Supressão de ruído, limiar VAD, dispositivos e teste de retorno local.</div></div></div>
            <button class="btn ${sp.mic_test_active ? "btn-danger" : "btn-emerald"}" id="btn-mic-test">${SVG.mic}<span>${sp.mic_test_active ? "Parar Teste Mic" : "Testar Microfone"}</span></button>
          </div>
          <div class="card" style="display:flex;flex-direction:column;gap:14px;">
            <div class="grid-2">
              <div><label class="stat-label">Microfone (Entrada)</label><select id="sp-in-dev" class="input-field" style="margin-top:6px"><option value="">Padrão do Windows</option>${(sp.input_devices || []).map((d) => `<option value="${d.id}" ${sp.input_device_id === d.id ? "selected" : ""}>${esc(d.name)}</option>`).join("")}</select></div>
              <div><label class="stat-label">Saída (Fone / Caixa)</label><select id="sp-out-dev" class="input-field" style="margin-top:6px"><option value="">Padrão do Windows</option>${(sp.output_devices || []).map((d) => `<option value="${d.id}" ${sp.output_device_id === d.id ? "selected" : ""}>${esc(d.name)}</option>`).join("")}</select></div>
            </div>
            <div class="grid-2">
              <div><label class="stat-label">Supressão de Ruído</label><select id="sp-ns" class="input-field" style="margin-top:6px">${["Off", "Low", "Medium", "High"].map((lvl) => `<option value="${lvl}" ${sp.noise_suppression === lvl ? "selected" : ""}>${lvl}</option>`).join("")}</select></div>
              <div><label class="stat-label">Limiar VAD (${Math.round(sp.vad_threshold_db)} dB)</label><input type="range" id="sp-vad" min="-65" max="-15" value="${Math.round(sp.vad_threshold_db)}" style="width:100%;margin-top:12px" /></div>
            </div>
            <div style="display:flex;justify-content:flex-end;"><button class="btn btn-primary" id="btn-sp-save-audio">Salvar Áudio</button></div>
          </div>
        </div>
      `;
    } else {
      mainHtml = `
        <div class="speake-chat-wrap">
          ${sp.call.kind === "incoming" ? `
            <div class="card card-emerald" style="display:flex;align-items:center;justify-content:space-between;">
              <div><strong>Chamada recebida de ${esc(sp.call.friend_name)}</strong><div style="color:var(--text-muted);font-size:11.5px;">${esc(sp.call.from_tag)}</div></div>
              <div style="display:flex;gap:8px;">
                <button class="btn btn-emerald" id="btn-call-acc">${SVG.phone}<span>Atender</span></button>
                <button class="btn btn-danger" id="btn-call-hang">Recusar</button>
              </div>
            </div>
          ` : sp.call.kind === "active" || sp.call.kind === "outgoing" ? `
            <div class="voice-stage">
              <div class="voice-stage-peers">
                <div style="display:flex;align-items:center;gap:12px;">
                  <div class="avatar-circle lg ${sp.local_speaking ? "speaking" : ""}">${esc(initialsOf(sp.display_name))}</div>
                  <div class="avatar-circle lg ${sp.remote_speaking ? "speaking" : ""}" style="background:linear-gradient(135deg,#2dd4a0,#5e72ff)">${esc(initialsOf(sp.call.friend_name || (activeFriend ? activeFriend.name : "Peer")))}</div>
                </div>
                <div>
                  <span class="pill-badge ok">${sp.call.kind === "active" ? "EM CHAMADA · CLOUDFLARE TURN" : "CHAMANDO..."}</span>
                  <div style="font-size:17px;font-weight:800;margin-top:6px;">${esc(sp.call.friend_name || (activeFriend ? activeFriend.name : ""))}</div>
                  <div style="font-family:var(--font-mono);font-size:11.5px;color:var(--emerald);margin-top:2px;">${sp.latency_ms ? `${sp.latency_ms} ms` : "Conectando..."} · 16 kHz DSP</div>
                </div>
              </div>
              <div style="display:flex;gap:10px;">
                <button class="voice-ctrl-btn ${sp.muted ? "active" : ""}" id="btn-sp-mute" title="${sp.muted ? "Desmutar" : "Mutar microfone"}">${SVG.mic}</button>
                <button class="voice-ctrl-btn ${sp.deafened ? "active" : ""}" id="btn-sp-deaf" title="${sp.deafened ? "Ativar áudio" : "Silenciar áudio"}">${SVG.headphones}</button>
                <button class="voice-ctrl-btn danger" id="btn-call-hang" title="Desligar chamada">${SVG.phone}</button>
              </div>
            </div>
          ` : ""}

          ${activeFriend ? `
            <div class="page-header">
              <div style="display:flex;align-items:center;gap:12px;">
                <div class="avatar-circle">${esc(initialsOf(activeFriend.name))}<span class="avatar-status-dot ${activeFriend.online ? "online" : ""}"></span></div>
                <div>
                  <div class="page-title" style="font-size:17px;">${esc(activeFriend.name)}</div>
                  <div class="page-subtitle">${esc(activeFriend.tag)} · ${activeFriend.online ? "Online" : "Offline"}</div>
                </div>
              </div>
              <div style="display:flex;gap:8px;">
                ${sp.call.kind === "idle" ? `<button class="btn btn-emerald" id="btn-start-call">${SVG.phone}<span>Ligar por Voz</span></button>` : ""}
                <button class="btn btn-danger" id="btn-rm-friend">Remover</button>
              </div>
            </div>
            <div class="chat-messages" id="chat-box">
              ${(activeFriend.messages || []).length === 0 ? `<div style="color:var(--text-muted);text-align:center;margin:auto;">Envie texto, foto (ou Ctrl+V) ou mensagem de voz para ${esc(activeFriend.name)}.</div>` : activeFriend.messages.map((m) => `
                <div class="chat-bubble ${m.outgoing ? "out" : ""}">
                  <div style="font-size:10.5px;color:var(--text-muted);margin-bottom:3px;">${esc(m.sender)} · ${esc(m.timestamp)}</div>
                  ${renderChatBubbleBody(m)}
                </div>
              `).join("")}
            </div>
            ${state.speakeRec ? `
              <div class="rec-bar">
                <div style="display:flex;align-items:center;gap:10px;">
                  <span class="rec-dot"></span>
                  <strong style="font-size:12.5px;">Gravando mensagem de voz...</strong>
                  <span id="rec-timer" style="font-family:var(--font-mono);color:var(--danger);font-weight:700;">0:00</span>
                </div>
                <div style="display:flex;gap:8px;">
                  <button class="btn btn-danger" id="btn-rec-cancel">Cancelar</button>
                  <button class="btn btn-emerald" id="btn-rec-send">${SVG.send}<span>Enviar Áudio</span></button>
                </div>
              </div>
            ` : `
              <div class="chat-composer">
                <input id="sp-photo-file" type="file" accept="image/*" style="display:none" />
                <button class="chat-tool-btn" id="btn-sp-photo" title="Enviar Foto (ou cole print com Ctrl+V)">${SVG.image}</button>
                <button class="chat-tool-btn" id="btn-sp-voice-rec" title="Gravar Mensagem de Voz">${SVG.mic}</button>
                <input id="sp-chat-input" class="input-field" placeholder="Mensagem para ${esc(activeFriend.name)}... (Ctrl+V cola fotos)" />
                <button class="btn btn-primary" id="btn-sp-send">${SVG.send}<span>Enviar</span></button>
              </div>
            `}
          ` : `
            <section class="cinema-hero" style="margin:auto;max-width:660px;width:100%;">
              <div>
                <div class="hero-eyebrow">${SVG.headphones}<span>SPEAKE CLOUD VOICE · CLOUDFLARE TURN</span></div>
                <div class="hero-headline">Voz Ultra-Baixa Latência & Chat</div>
                <div class="hero-desc">Compartilhe sua tag permanente <strong style="color:var(--emerald);font-family:var(--font-mono)">${esc(sp.user_tag)}</strong> ou adicione um amigo para conversar com supressão de ruído DSP e chamadas em segundo plano.</div>
                <div style="display:flex;gap:10px;margin-top:16px;">
                  <button class="btn btn-emerald" id="btn-go-reqs">${SVG.plus}<span>Adicionar Amigo</span></button>
                  <button class="btn" id="btn-copy-tag-hero">${SVG.copy}<span>Copiar Minha Tag</span></button>
                </div>
              </div>
            </section>
          `}
        </div>
      `;
    }

    ws.innerHTML = `
      <div class="split-layout">
        <aside class="side-nav">
          <div class="card" style="padding:12px;margin-bottom:8px;">
            <div style="display:flex;align-items:center;justify-content:space-between;">
              <strong>${esc(sp.display_name)}</strong>
              <span class="pill-badge ${sp.connected ? "ok" : "warn"}">${sp.connected ? (sp.latency_ms ? `${sp.latency_ms}ms` : "ONLINE") : "OFF"}</span>
            </div>
            <div style="display:flex;align-items:center;justify-content:space-between;margin-top:6px;">
              <span style="font-family:var(--font-mono);font-size:11px;color:var(--text-secondary);">${esc(sp.user_tag)}</span>
              <button class="tb-icon-btn" id="btn-copy-tag" title="Copiar minha Tag" style="width:24px;height:24px;">${SVG.copy}</button>
            </div>
          </div>
          <button class="side-item ${state.speakeSubtab === "requests" ? "active" : ""}" data-sp-tab="requests">${SVG.plus}<span>Pedidos & Adicionar</span>${incomingReqs.length ? `<span class="side-badge">${incomingReqs.length}</span>` : ""}</button>
          <button class="side-item ${state.speakeSubtab === "audio" ? "active" : ""}" data-sp-tab="audio">${SVG.sliders}<span>Áudio & Supressão</span></button>
          <div class="side-group-title">Amigos (${sp.friends.length})</div>
          ${sp.friends.map((f) => `
            <button class="side-item ${state.speakeSubtab === "chat" && state.selectedFriendId === f.id ? "active" : ""}" data-friend="${esc(f.id)}">
              <span style="width:8px;height:8px;border-radius:50%;background:${f.online ? "var(--emerald)" : "var(--text-muted)"}"></span>
              <span style="flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${esc(f.name)}</span>
              ${f.unread ? `<span class="side-badge">${f.unread}</span>` : ""}
            </button>
          `).join("")}
        </aside>
        ${mainHtml}
      </div>
    `;

    const copyTag = document.getElementById("btn-copy-tag");
    if (copyTag) copyTag.onclick = () => { navigator.clipboard.writeText(sp.user_tag); toast(`Tag copiada: ${sp.user_tag}`); };
    const copyTagHero = document.getElementById("btn-copy-tag-hero");
    if (copyTagHero) copyTagHero.onclick = () => { navigator.clipboard.writeText(sp.user_tag); toast(`Tag copiada: ${sp.user_tag}`); };

    ws.querySelectorAll("[data-sp-tab]").forEach((b) => { b.onclick = () => { state.speakeSubtab = b.dataset.spTab; renderWorkspace(); }; });
    ws.querySelectorAll("[data-friend]").forEach((b) => { b.onclick = () => { state.speakeSubtab = "chat"; state.selectedFriendId = b.dataset.friend; renderWorkspace(); }; });

    const goReqs = document.getElementById("btn-go-reqs");
    if (goReqs) goReqs.onclick = () => { state.speakeSubtab = "requests"; renderWorkspace(); };

    const addBtn = document.getElementById("btn-sp-add");
    if (addBtn) addBtn.onclick = async () => {
      const name = document.getElementById("sp-add-name").value.trim();
      const tag = document.getElementById("sp-add-tag").value.trim();
      try { toast(await invoke("speake_add_friend_cmd", { name: name || tag, tag })); await refreshSpeake(); renderWorkspace(); } catch (e) { toast(String(e), true); }
    };

    ws.querySelectorAll("[data-acc]").forEach((b) => { b.onclick = async () => { await invoke("speake_accept_request_cmd", { tag: b.dataset.acc }); await refreshSpeake(); renderWorkspace(); }; });
    ws.querySelectorAll("[data-dec]").forEach((b) => { b.onclick = async () => { await invoke("speake_decline_request_cmd", { tag: b.dataset.dec }); await refreshSpeake(); renderWorkspace(); }; });

    const sendChat = async () => {
      const inp = document.getElementById("sp-chat-input");
      if (!inp || !inp.value.trim() || !activeFriend) return;
      const text = inp.value.trim();
      inp.value = "";
      await invoke("speake_send_chat_cmd", { friendId: activeFriend.id, text });
      await refreshSpeake();
      renderWorkspace();
    };
    const sendBtn = document.getElementById("btn-sp-send");
    if (sendBtn) sendBtn.onclick = sendChat;

    const sendPhotoFile = async (file) => {
      if (!file || !activeFriend) return;
      try {
        toast("Comprimindo e enviando foto...");
        const { mime, dataB64 } = await compressImageFile(file);
        const inp = document.getElementById("sp-chat-input");
        const caption = inp ? inp.value.trim() : "";
        if (inp) inp.value = "";
        await invoke("speake_send_media_cmd", {
          friendId: activeFriend.id,
          kind: "image",
          mime,
          dataB64,
          caption: caption || null,
          durationS: null,
        });
        await refreshSpeake();
        renderWorkspace();
        toast("Foto enviada.");
      } catch (err) {
        toast(String(err), true);
      }
    };

    const photoBtn = document.getElementById("btn-sp-photo");
    const photoInput = document.getElementById("sp-photo-file");
    if (photoBtn && photoInput) {
      photoBtn.onclick = () => photoInput.click();
      photoInput.onchange = (e) => {
        const f = e.target.files && e.target.files[0];
        if (f) sendPhotoFile(f);
      };
    }

    const chatInp = document.getElementById("sp-chat-input");
    if (chatInp) {
      chatInp.onkeydown = (e) => { if (e.key === "Enter") sendChat(); };
      chatInp.onpaste = (e) => {
        const items = e.clipboardData && e.clipboardData.items;
        if (!items) return;
        for (const item of items) {
          if (item.type && item.type.startsWith("image/")) {
            e.preventDefault();
            const f = item.getAsFile();
            if (f) sendPhotoFile(f);
            return;
          }
        }
      };
    }

    const recStartBtn = document.getElementById("btn-sp-voice-rec");
    if (recStartBtn && activeFriend) {
      recStartBtn.onclick = async () => {
        try {
          if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
            throw new Error("Microfone indisponível neste ambiente.");
          }
          const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
          const mime = MediaRecorder.isTypeSupported("audio/webm;codecs=opus")
            ? "audio/webm;codecs=opus"
            : MediaRecorder.isTypeSupported("audio/webm")
            ? "audio/webm"
            : "";
          const recorder = mime ? new MediaRecorder(stream, { mimeType: mime, audioBitsPerSecond: 32000 }) : new MediaRecorder(stream);
          const recObj = {
            recorder,
            stream,
            chunks: [],
            startedAt: Date.now(),
            friendId: activeFriend.id,
            mime: mime || "audio/webm",
            cancelled: false,
            timerId: null,
          };
          recorder.ondataavailable = (ev) => {
            if (ev.data && ev.data.size > 0) recObj.chunks.push(ev.data);
          };
          recorder.onstop = async () => {
            stream.getTracks().forEach((t) => t.stop());
            if (recObj.cancelled || recObj.chunks.length === 0) return;
            try {
              const durationS = Math.max(0.5, (Date.now() - recObj.startedAt) / 1000);
              const blob = new Blob(recObj.chunks, { type: recObj.mime });
              const dataB64 = await blobToBase64(blob);
              await invoke("speake_send_media_cmd", {
                friendId: recObj.friendId,
                kind: "audio",
                mime: recObj.mime,
                dataB64,
                caption: null,
                durationS,
              });
              await refreshSpeake();
              renderWorkspace();
              toast("Mensagem de voz enviada.");
            } catch (err) {
              toast(String(err), true);
            }
          };
          recorder.start(250);
          recObj.timerId = setInterval(() => {
            const el = document.getElementById("rec-timer");
            if (el) el.textContent = fmtDuration((Date.now() - recObj.startedAt) / 1000);
            if (Date.now() - recObj.startedAt >= 90_000) {
              // Auto-stop at 90s to keep payload compact
              clearInterval(recObj.timerId);
              if (recorder.state !== "inactive") recorder.stop();
              state.speakeRec = null;
              renderWorkspace();
            }
          }, 250);
          state.speakeRec = recObj;
          renderWorkspace();
        } catch (err) {
          toast(`Não foi possível gravar áudio: ${err.message || err}`, true);
        }
      };
    }

    const recCancelBtn = document.getElementById("btn-rec-cancel");
    if (recCancelBtn) {
      recCancelBtn.onclick = () => {
        cancelVoiceRecording();
        renderWorkspace();
      };
    }
    const recSendBtn = document.getElementById("btn-rec-send");
    if (recSendBtn) {
      recSendBtn.onclick = () => {
        const rec = state.speakeRec;
        if (!rec) return;
        clearInterval(rec.timerId);
        state.speakeRec = null;
        if (rec.recorder.state !== "inactive") rec.recorder.stop();
        renderWorkspace();
      };
    }

    // Bind Lightbox for chat photos
    if (activeFriend) {
      const msgMap = new Map((activeFriend.messages || []).map((m) => [String(m.id), m]));
      ws.querySelectorAll("[data-lightbox]").forEach((el) => {
        el.onclick = () => {
          const m = msgMap.get(el.dataset.lightbox);
          const media = m && parseChatMedia(m.text);
          if (!media) return;
          const src = `data:${media.mime || "image/jpeg"};base64,${media.data}`;
          showModal(`
            <div style="display:flex;justify-content:space-between;align-items:center;">
              <strong>Foto de ${esc(m.sender)} (${esc(m.timestamp)})</strong>
              <div style="display:flex;gap:8px;">
                <a class="btn btn-emerald" href="${src}" download="speake_${esc(m.id)}.jpg">${SVG.download}<span>Salvar</span></a>
                <button class="btn" id="lb-close">Fechar</button>
              </div>
            </div>
            <img class="lightbox-img" src="${src}" alt="" />
          `, () => {
            document.getElementById("lb-close").onclick = closeModal;
          });
        };
      });

      // Bind Voice Message Players
      ws.querySelectorAll("[data-vplay]").forEach((btn) => {
        btn.onclick = () => {
          const mid = btn.dataset.vplay;
          const m = msgMap.get(mid);
          const media = m && parseChatMedia(m.text);
          if (!media) return;

          if (state.speakePlayingMsgId === mid && state.speakeAudioEl) {
            stopActiveVoicePlayback();
            btn.innerHTML = SVG.play;
            return;
          }
          stopActiveVoicePlayback();
          const audio = new Audio(`data:${media.mime || "audio/webm"};base64,${media.data}`);
          state.speakeAudioEl = audio;
          state.speakePlayingMsgId = mid;
          btn.innerHTML = SVG.pause;

          audio.ontimeupdate = () => {
            const fill = ws.querySelector(`[data-vfill="${CSS.escape(mid)}"]`);
            const tm = ws.querySelector(`[data-vtime="${CSS.escape(mid)}"]`);
            const dur = Number.isFinite(audio.duration) && audio.duration > 0 ? audio.duration : (media.duration_s || 1);
            if (fill) fill.style.width = `${Math.min(100, (audio.currentTime / dur) * 100)}%`;
            if (tm) tm.textContent = fmtDuration(audio.currentTime);
          };
          audio.onended = () => {
            state.speakePlayingMsgId = null;
            state.speakeAudioEl = null;
            btn.innerHTML = SVG.play;
            const fill = ws.querySelector(`[data-vfill="${CSS.escape(mid)}"]`);
            if (fill) fill.style.width = "0%";
          };
          audio.play().catch((err) => {
            stopActiveVoicePlayback();
            btn.innerHTML = SVG.play;
            toast(`Erro ao reproduzir áudio: ${err.message || err}`, true);
          });
        };
      });

      const chatBox = document.getElementById("chat-box");
      if (chatBox) chatBox.scrollTop = chatBox.scrollHeight;
    }

    const startCall = document.getElementById("btn-start-call");
    if (startCall && activeFriend) startCall.onclick = async () => { await invoke("speake_start_call_cmd", { friendId: activeFriend.id }); await refreshSpeake(); renderWorkspace(); };
    const accCall = document.getElementById("btn-call-acc");
    if (accCall) accCall.onclick = async () => { await invoke("speake_accept_call_cmd"); await refreshSpeake(); renderWorkspace(); };
    const hangCall = document.getElementById("btn-call-hang");
    if (hangCall) hangCall.onclick = async () => { await invoke("speake_hangup_cmd"); await refreshSpeake(); renderWorkspace(); };
    const muteBtn = document.getElementById("btn-sp-mute");
    if (muteBtn) muteBtn.onclick = async () => { await invoke("speake_toggle_mute_cmd"); await refreshSpeake(); renderWorkspace(); };
    const deafBtn = document.getElementById("btn-sp-deaf");
    if (deafBtn) deafBtn.onclick = async () => { await invoke("speake_toggle_deafen_cmd"); await refreshSpeake(); renderWorkspace(); };
    const rmBtn = document.getElementById("btn-rm-friend");
    if (rmBtn && activeFriend) rmBtn.onclick = async () => { await invoke("speake_remove_friend_cmd", { friendId: activeFriend.id }); state.selectedFriendId = null; await refreshSpeake(); renderWorkspace(); };

    const micTest = document.getElementById("btn-mic-test");
    if (micTest) micTest.onclick = async () => { await invoke("speake_toggle_mic_test_cmd"); await refreshSpeake(); renderWorkspace(); };
    const saveAudio = document.getElementById("btn-sp-save-audio");
    if (saveAudio) saveAudio.onclick = async () => {
      const inVal = document.getElementById("sp-in-dev").value;
      const outVal = document.getElementById("sp-out-dev").value;
      const noise = document.getElementById("sp-ns").value;
      const vadDb = +document.getElementById("sp-vad").value;
      await invoke("speake_set_voice_cfg_cmd", {
        noise,
        vadDb,
        inputId: inVal === "" ? null : +inVal,
        outputId: outVal === "" ? null : +outVal,
      });
      toast("Configurações de áudio salvas.");
    };
  }

  // ============================================================================
  // RENDER TAB 4: SHIELD
  // ============================================================================
  function renderShield(ws) {
    const sh = state.shield || { config: {}, scan: { running: false, files_scanned: 0, threats_found: 0 }, findings: [], quarantine: [] };
    const cfg = sh.config || {};
    const sc = sh.scan || {};

    let bodyHtml = "";
    if (state.shieldSubtab === "findings") {
      bodyHtml = `
        <div class="page-header"><div class="page-title-group"><div class="page-icon">${SVG.shield}</div><div><div class="page-title">Detecções (${sh.findings.length})</div><div class="page-subtitle">Ameaças e arquivos suspeitos identificados nas varreduras.</div></div></div></div>
        ${sh.findings.length === 0 ? `<div class="card" style="color:var(--emerald)">Nenhuma ameaça detectada. Sistema limpo.</div>` : sh.findings.map((f) => `
          <div class="list-row">
            <div>
              <strong>${esc(f.threat_name)}</strong> <span class="pill-badge danger">Score ${f.score}</span>
              <div style="font-size:11px;font-family:var(--font-mono);color:var(--text-muted);margin-top:2px;">${esc(f.path)}</div>
            </div>
            <button class="btn btn-danger" data-quar="${esc(f.id)}">Quarentena</button>
          </div>
        `).join("")}
      `;
    } else if (state.shieldSubtab === "quarantine") {
      bodyHtml = `
        <div class="page-header"><div class="page-title-group"><div class="page-icon">${SVG.trash}</div><div><div class="page-title">Cofre de Quarentena (${sh.quarantine.length})</div><div class="page-subtitle">Arquivos isolados e criptografados.</div></div></div></div>
        ${sh.quarantine.length === 0 ? `<div class="card" style="color:var(--text-muted)">Cofre de quarentena vazio.</div>` : sh.quarantine.map((q) => `
          <div class="list-row">
            <div><strong>${esc(q.original_path)}</strong><div style="font-size:11px;color:var(--text-muted)">${esc(q.threat_name)}</div></div>
            <div style="display:flex;gap:8px;">
              <button class="btn" data-qrest="${esc(q.id)}">Restaurar</button>
              <button class="btn btn-danger" data-qshred="${esc(q.id)}">Destruir</button>
            </div>
          </div>
        `).join("")}
      `;
    } else {
      const emblemCls = sc.running ? "scanning" : sh.findings.length > 0 ? "alert" : "";
      const statusHeadline = sc.running
        ? "Varredura Ativa em Andamento"
        : sh.findings.length > 0
        ? `${sh.findings.length} Ameaça(s) Encontrada(s)`
        : "Sistema Monitorado e Seguro";
      bodyHtml = `
        <section class="cinema-hero shield-hero">
          <div style="display:flex;align-items:center;gap:22px;">
            <div class="shield-emblem ${emblemCls}">${SVG.shield}</div>
            <div>
              <div class="hero-eyebrow">${SVG.shield}<span>GG-OPT SHIELD · HEURÍSTICA + CLOUD + ANTI-RANSOMWARE</span></div>
              <div class="hero-headline">${statusHeadline}</div>
              <div class="hero-desc">Motor nativo em Rust com verificação SHA-256, entropia de binários, proteção anti-ransomware Honeypot e bloqueio de servidores C2.</div>
              <div style="display:flex;gap:10px;margin-top:16px;flex-wrap:wrap;">
                ${sc.running
                  ? `<button class="btn btn-danger" id="btn-sh-cancel">Cancelar Varredura</button>`
                  : `<button class="btn btn-emerald" id="btn-sh-quick">${SVG.bolt}<span>Varredura Relâmpago</span></button><button class="btn btn-primary" id="btn-sh-full">${SVG.shield}<span>Varredura Completa</span></button>`}
              </div>
            </div>
          </div>
        </section>
        ${sc.running || sc.summary ? `
          <div class="card card-accent">
            <div style="display:flex;justify-content:space-between;margin-bottom:6px;">
              <strong>${sc.running ? "Varredura em andamento..." : esc(sc.summary || "Concluída")}</strong>
              <span style="font-family:var(--font-mono);font-size:12px;">${sc.files_scanned || 0} arquivos · ${sc.threats_found || 0} ameaça(s)</span>
            </div>
            <div class="progress-track"><div class="progress-fill green" style="width:${sc.running ? Math.min(96, Math.max(8, ((sc.files_scanned || 0) / Math.max(1, sc.files_total_est || 1000)) * 100)) : 100}%"></div></div>
            ${sc.current_path ? `<div style="font-size:11px;font-family:var(--font-mono);color:var(--text-muted);margin-top:6px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(sc.current_path)}</div>` : ""}
          </div>
        ` : ""}
        <div class="grid-3">
          <div class="card" style="display:flex;justify-content:space-between;align-items:center;gap:12px;">
            <div><strong>Proteção em Tempo Real</strong><div style="color:var(--text-muted);font-size:11.5px;margin-top:3px;">Monitoramento de arquivos (desativado por padrão)</div></div>
            <div class="switch ${cfg.realtime_enabled ? "on" : ""}" id="sw-sh-rt"></div>
          </div>
          <div class="card" style="display:flex;justify-content:space-between;align-items:center;gap:12px;">
            <div><strong>Anti-Ransomware Honeypot</strong><div style="color:var(--text-muted);font-size:11.5px;margin-top:3px;">Arquivo canário oculto em Documentos</div></div>
            <div class="switch ${cfg.ransomware_honeypot_enabled ? "on" : ""}" id="sw-sh-hp"></div>
          </div>
          <div class="card" style="display:flex;justify-content:space-between;align-items:center;gap:12px;">
            <div><strong>Bloqueio Hosts C2</strong><div style="color:var(--text-muted);font-size:11.5px;margin-top:3px;">Bloqueia domínios maliciosos conhecidos</div></div>
            <div class="switch ${cfg.c2_hosts_shield_enabled ? "on" : ""}" id="sw-sh-c2"></div>
          </div>
        </div>
      `;
    }

    ws.innerHTML = `
      <div class="split-layout">
        <aside class="side-nav">
          <div class="side-group-title">Shield Security</div>
          <button class="side-item ${state.shieldSubtab === "overview" ? "active-green" : ""}" data-sh="overview">${SVG.shield}<span>Proteção & Scanner</span></button>
          <button class="side-item ${state.shieldSubtab === "findings" ? "active-green" : ""}" data-sh="findings">${SVG.bolt}<span>Detecções</span><span class="side-badge">${sh.findings.length}</span></button>
          <button class="side-item ${state.shieldSubtab === "quarantine" ? "active-green" : ""}" data-sh="quarantine">${SVG.trash}<span>Quarentena</span><span class="side-badge">${sh.quarantine.length}</span></button>
        </aside>
        <div class="main-scroll">${bodyHtml}</div>
      </div>
    `;

    ws.querySelectorAll("[data-sh]").forEach((b) => { b.onclick = () => { state.shieldSubtab = b.dataset.sh; renderWorkspace(); }; });
    const qBtn = document.getElementById("btn-sh-quick");
    if (qBtn) qBtn.onclick = async () => { await invoke("shield_start_scan_cmd", { mode: "quick", customPath: null }); await refreshShield(); renderWorkspace(); };
    const fBtn = document.getElementById("btn-sh-full");
    if (fBtn) fBtn.onclick = async () => { await invoke("shield_start_scan_cmd", { mode: "full", customPath: null }); await refreshShield(); renderWorkspace(); };
    const cBtn = document.getElementById("btn-sh-cancel");
    if (cBtn) cBtn.onclick = async () => { await invoke("shield_cancel_scan_cmd"); await refreshShield(); renderWorkspace(); };

    const swRt = document.getElementById("sw-sh-rt");
    if (swRt) swRt.onclick = async () => { await invoke("shield_toggle_realtime_cmd", { enabled: !cfg.realtime_enabled }); await refreshShield(); renderWorkspace(); };
    const swHp = document.getElementById("sw-sh-hp");
    if (swHp) swHp.onclick = async () => { await invoke("shield_toggle_honeypot_cmd", { enabled: !cfg.ransomware_honeypot_enabled }); await refreshShield(); renderWorkspace(); };
    const swC2 = document.getElementById("sw-sh-c2");
    if (swC2) swC2.onclick = async () => {
      try { toast(await invoke("shield_toggle_c2_cmd", { enabled: !cfg.c2_hosts_shield_enabled })); await refreshShield(); renderWorkspace(); } catch (e) { toast(String(e), true); }
    };

    ws.querySelectorAll("[data-quar]").forEach((b) => { b.onclick = async () => { try { toast(await invoke("shield_quarantine_cmd", { findingId: b.dataset.quar })); await refreshShield(); renderWorkspace(); } catch (e) { toast(String(e), true); } }; });
    ws.querySelectorAll("[data-qrest]").forEach((b) => { b.onclick = async () => { try { toast(await invoke("shield_restore_quarantine_cmd", { entryId: b.dataset.qrest })); await refreshShield(); renderWorkspace(); } catch (e) { toast(String(e), true); } }; });
    ws.querySelectorAll("[data-qshred]").forEach((b) => { b.onclick = async () => { try { toast(await invoke("shield_shred_quarantine_cmd", { entryId: b.dataset.qshred })); await refreshShield(); renderWorkspace(); } catch (e) { toast(String(e), true); } }; });
  }

  // ============================================================================
  // RENDER TAB 5: GREEN GAMES (STEAM STORE x BIT-TORRENT EMBEDDED + ACHIEVEMENTS)
  // ============================================================================
  function renderGreenGames(ws) {
    const gr = state.green || { games: [], installed: {}, downloads: {}, download_dir: "", syncing: false, achievements_summary: {} };
    const dls = Object.values(gr.downloads || {});
    const activeDlCount = dls.filter((d) => ["downloading", "fetching", "paused"].includes(d.state)).length;
    const totalDownBps = dls.filter((d) => d.state === "downloading").reduce((a, b) => a + (b.download_speed_bps || 0), 0);
    const achSummary = gr.achievements_summary || {};
    let totalAchUnlocked = 0;
    let totalAchAll = 0;
    Object.values(achSummary).forEach((pair) => {
      if (Array.isArray(pair)) {
        totalAchUnlocked += pair[0] || 0;
        totalAchAll += pair[1] || 0;
      }
    });

    const allGames = gr.games || [];
    const selectedGame =
      allGames.find((g) => g.id === (state.greenAchGameId || state.greenSelectedId)) ||
      allGames.find((g) => Boolean((gr.installed || {})[g.id])) ||
      allGames[0] ||
      null;

    let bodyHtml = "";
    if (state.greenSubtab === "achievements") {
      const ach = state.greenAch;
      const items = (ach && ach.items) || [];
      const filteredItems = items.filter((it) => {
        if (state.greenAchFilter === "unlocked") return it.unlocked;
        if (state.greenAchFilter === "locked") return !it.unlocked;
        return true;
      });
      const pct = ach ? Math.round(ach.pct || 0) : 0;
      const saveCount = ach && Array.isArray(ach.save_paths_found) ? ach.save_paths_found.length : 0;

      bodyHtml = `
        <div class="page-header">
          <div class="page-title-group">
            <div class="page-icon green">${SVG.trophy}</div>
            <div>
              <div class="page-title">Conquistas Steam Automáticas</div>
              <div class="page-subtitle">Busca conquistas da Steam pelo título do catálogo e sincroniza automaticamente com o save local do jogador.</div>
            </div>
          </div>
          ${selectedGame ? `
            <div style="display:flex;gap:8px;align-items:center;">
              <select id="gr-ach-select" class="input-field" style="width:230px;">
                ${allGames.map((g) => `<option value="${esc(g.id)}" ${selectedGame.id === g.id ? "selected" : ""}>${esc(g.title)}</option>`).join("")}
              </select>
              <button class="btn btn-emerald" id="btn-gr-ach-sync">${SVG.refresh}<span>Sincronizar Save</span></button>
            </div>
          ` : ""}
        </div>

        ${!selectedGame ? `
          <div class="card" style="color:var(--text-secondary);">
            Nenhum jogo carregado ainda. Sincronize o catálogo oficial Green Cloud para visualizar e monitorar conquistas automaticamente.
          </div>
        ` : `
          <div class="card card-emerald ach-summary-card">
            <div class="ach-summary-top">
              <div>
                <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;margin-bottom:4px;">
                  <strong style="font-size:16px;">${esc(selectedGame.title)}</strong>
                  ${ach && ach.app_id ? `<span class="pill-badge ok">Steam AppID ${ach.app_id}</span>` : `<span class="pill-badge">${ach && ach.loading ? "Buscando na Steam..." : "Aguardando schema Steam"}</span>`}
                  <span class="pill-badge ${saveCount > 0 ? "ok" : ""}">${saveCount > 0 ? `${saveCount} save(s) sincronizado(s)` : "Monitorando pasta de saves"}</span>
                </div>
                <div style="font-size:12px;color:var(--text-secondary);">
                  ${ach ? `${ach.unlocked_count} de ${ach.total} conquistas desbloqueadas · Monitoramento ativo em segundo plano (3s)` : "Carregando conquistas..."}
                </div>
              </div>
              <div class="ach-pct-big">${pct}%</div>
            </div>
            <div class="progress-track"><div class="progress-fill green" style="width:${Math.min(100, pct)}%"></div></div>
            ${saveCount > 0 ? `<div style="font-size:11px;font-family:var(--font-mono);color:var(--text-muted);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">Save: ${esc(ach.save_paths_found[0])}</div>` : ""}
          </div>

          <div class="ach-filter-row">
            <div style="display:flex;gap:8px;">
              <button class="btn ${state.greenAchFilter === "all" ? "btn-emerald" : ""}" data-ach-filter="all">Todas (${items.length})</button>
              <button class="btn ${state.greenAchFilter === "unlocked" ? "btn-emerald" : ""}" data-ach-filter="unlocked">Desbloqueadas (${items.filter((x) => x.unlocked).length})</button>
              <button class="btn ${state.greenAchFilter === "locked" ? "btn-emerald" : ""}" data-ach-filter="locked">Bloqueadas (${items.filter((x) => !x.unlocked).length})</button>
            </div>
          </div>

          ${ach && ach.loading && items.length === 0 ? `
            <div class="card" style="color:var(--text-secondary);">Consultando conquistas públicas na Steam para <strong>${esc(selectedGame.title)}</strong>...</div>
          ` : filteredItems.length === 0 ? `
            <div class="card" style="color:var(--text-muted);">
              ${items.length === 0 ? "Nenhuma conquista pública encontrada para este título ainda. Clique em Sincronizar Save para tentar novamente." : "Nenhuma conquista neste filtro."}
            </div>
          ` : `
            <div class="ach-grid">
              ${filteredItems.map((it) => {
                const isRare = it.global_pct > 0 && it.global_pct < 10;
                const unlockedDate = it.unlocked && it.unlocked_unix > 0
                  ? new Date(it.unlocked_unix * 1000).toLocaleDateString("pt-BR")
                  : "";
                return `
                  <div class="ach-card ${it.unlocked ? "unlocked" : "locked"}">
                    <div class="ach-icon">${SVG.trophy}</div>
                    <div class="ach-info">
                      <div class="ach-title" title="${esc(it.display_name)}">${esc(it.display_name)}</div>
                      <div class="ach-desc" title="${esc(it.description || it.api_name)}">${esc(it.description || it.api_name)}</div>
                      <div class="ach-meta">
                        <span>${it.global_pct > 0 ? `${it.global_pct.toFixed(1)}% dos jogadores` : "Conquista local"}</span>
                        ${isRare ? `<span class="ach-rare-tag">RARA</span>` : ""}
                        ${it.unlocked ? `<span style="color:var(--emerald);margin-left:auto;">${unlockedDate ? `Liberada ${unlockedDate}` : "Liberada"}</span>` : ""}
                      </div>
                    </div>
                  </div>
                `;
              }).join("")}
            </div>
          `}
        `}
      `;
    } else if (state.greenSubtab === "downloads") {
      bodyHtml = `
        <div class="page-header"><div class="page-title-group"><div class="page-icon green">${SVG.download}</div><div><div class="page-title">Downloads BitTorrent (${dls.length})</div><div class="page-subtitle">Motor P2P embarcado — sem cliente externo necessário.</div></div></div></div>
        ${dls.length === 0 ? `<div class="card" style="color:var(--text-muted)">Nenhum download iniciado.</div>` : dls.map((d) => `
          <div class="card">
            <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;">
              <div><strong>${esc(d.title)}</strong><div style="font-size:11px;font-family:var(--font-mono);color:var(--text-muted)">${esc(d.output_dir)}</div></div>
              <div style="display:flex;gap:8px;">
                ${d.state === "completed" ? `<button class="btn btn-emerald" data-glaunch="${esc(d.game_id)}">${SVG.play}<span>Jogar</span></button><button class="btn" data-gfolder="${esc(d.game_id)}">Pasta</button>` : ""}
                ${["downloading", "fetching", "paused", "error"].includes(d.state) ? `<button class="btn btn-primary" data-gdlmodal="${esc(d.game_id)}">Detalhes</button>` : ""}
                ${["downloading", "fetching"].includes(d.state) ? `<button class="btn" data-gpause="${esc(d.game_id)}">Pausar</button><button class="btn btn-danger" data-gcancel="${esc(d.game_id)}">Cancelar</button>` : ""}
                ${d.state === "paused" ? `<button class="btn btn-emerald" data-gresume="${esc(d.game_id)}">Retomar</button><button class="btn btn-danger" data-gcancel="${esc(d.game_id)}">Cancelar</button>` : ""}
              </div>
            </div>
            <div class="progress-track"><div class="progress-fill green" style="width:${Math.min(100, d.progress_pct || 0)}%"></div></div>
            <div style="font-size:11.5px;font-family:var(--font-mono);color:var(--text-secondary);margin-top:6px;">
              ${d.state === "fetching" ? "Conectando peers / metadata magnet..." : d.state === "error" ? `Erro: ${esc(d.error || "")}` : `${(d.progress_pct || 0).toFixed(1)}% · ${fmtBytes(d.progress_bytes)} / ${fmtBytes(d.total_bytes)} · ↓ ${fmtSpeed(d.download_speed_bps)} · ${d.peers_live || 0} peers`}
            </div>
          </div>
        `).join("")}
      `;
    } else if (state.greenSubtab === "sources") {
      bodyHtml = `
        <div class="page-header"><div class="page-title-group"><div class="page-icon green">${SVG.folder}</div><div><div class="page-title">Pasta & Cloud</div><div class="page-subtitle">Catálogo sincronizado automaticamente via Green Cloud Oficial.</div></div></div></div>
        ${gr.last_sync_status ? `<div class="card" style="padding:12px 16px;color:var(--emerald);font-size:12px;">${esc(gr.last_sync_status)}</div>` : ""}
        <div class="card card-emerald">
          <h3 style="margin-bottom:4px;">Catálogo Oficial Green Cloud</h3>
          <p style="color:var(--text-secondary);font-size:12px;margin-bottom:12px;">Os jogos do estúdio são atualizados diretamente da nuvem oficial com conquistas e capas automáticas.</p>
          <div style="display:flex;gap:8px;">
            <button class="btn btn-emerald" id="btn-gr-cloud">${SVG.refresh}<span>${gr.syncing ? "Sincronizando..." : "Atualizar Catálogo Agora"}</span></button>
          </div>
        </div>
        <div class="card">
          <h3 style="margin-bottom:8px;">Pasta de Downloads</h3>
          <div style="display:flex;gap:8px;">
            <input id="gr-dir-inp" class="input-field" value="${esc(gr.download_dir)}" />
            <button class="btn btn-emerald" id="btn-gr-dir">Salvar Pasta</button>
            <button class="btn" id="btn-gr-open-dir">${SVG.folder}<span>Abrir</span></button>
          </div>
        </div>
      `;
    } else {
      const q = state.greenSearch.trim().toLowerCase();
      const filtered = allGames.filter((g) => !q || `${g.title} ${g.author} ${g.genre}`.toLowerCase().includes(q));
      const PAGE_SIZE = 36;
      const totalPages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
      if (state.greenPage >= totalPages) state.greenPage = 0;
      const pageGames = filtered.slice(state.greenPage * PAGE_SIZE, (state.greenPage + 1) * PAGE_SIZE);
      const hero = filtered.find((g) => g.id === state.greenSelectedId) || filtered[0] || null;
      const heroInst = hero ? gr.installed[hero.id] : null;
      const heroDl = hero ? gr.downloads[hero.id] : null;
      const heroAchPair = hero ? achSummary[hero.id] : null;

      bodyHtml = `
        <div class="page-header">
          <div class="page-title-group"><div class="page-icon green">${SVG.gamepad}</div><div><div class="page-title">Green Games</div><div class="page-subtitle">Catálogo oficial com download BitTorrent embutido, capas e conquistas Steam automáticas.</div></div></div>
          <div style="display:flex;gap:8px;align-items:center;">
            <div class="search-box" style="width:240px">${SVG.search}<input id="gr-search" placeholder="Buscar no catálogo..." value="${esc(state.greenSearch)}" /></div>
            <button class="btn btn-emerald" id="btn-gr-sync-top">${SVG.refresh}<span>${gr.syncing ? "Sincronizando..." : "Sincronizar"}</span></button>
          </div>
        </div>

        ${hero ? `
          <section class="cinema-hero green-store-hero green-hero">
            ${state.greenCoverCache.get(hero.id) ? `<img class="green-backdrop-blur" src="${state.greenCoverCache.get(hero.id)}" alt="" />` : ""}
            <div class="green-hero-poster" data-gcover-hero="${esc(hero.id)}">
              ${state.greenCoverCache.get(hero.id) ? `<img src="${state.greenCoverCache.get(hero.id)}" alt="${esc(hero.title)}" />` : `<div class="game-poster-monogram" style="color:var(--emerald)">${esc(initialsOf(hero.title))}</div>`}
            </div>
            <div style="flex:1;display:flex;flex-direction:column;justify-content:space-between;">
              <div>
                <div style="display:flex;gap:6px;flex-wrap:wrap;margin-bottom:8px;">
                  <span class="pill-badge ${heroInst ? "ok" : heroDl && heroDl.state === "downloading" ? "indigo" : ""}">${heroInst ? "INSTALADO" : heroDl ? heroDl.state.toUpperCase() : "DISPONÍVEL"}</span>
                  ${hero.size ? `<span class="pill-badge">${esc(hero.size)}</span>` : ""}
                  ${hero.author ? `<span class="pill-badge">${esc(hero.author)}</span>` : ""}
                  ${hero.upload_date ? `<span class="pill-badge">${esc(fmtDate(hero.upload_date))}</span>` : ""}
                  ${heroAchPair && heroAchPair[1] > 0 ? `<span class="pill-badge ok">${heroAchPair[0]} / ${heroAchPair[1]} Conquistas</span>` : ""}
                </div>
                <h2 class="hero-headline" style="margin-bottom:6px;">${esc(hero.title)}</h2>
                ${hero.description ? `<p class="hero-desc">${esc(hero.description)}</p>` : ""}
                ${heroDl && ["downloading", "fetching", "paused"].includes(heroDl.state) ? `
                  <div style="margin-top:12px;">
                    <div class="progress-track"><div class="progress-fill green" style="width:${Math.min(100, heroDl.progress_pct || 0)}%"></div></div>
                    <div style="font-size:11.5px;font-family:var(--font-mono);color:var(--text-secondary);margin-top:4px;">${(heroDl.progress_pct || 0).toFixed(1)}% · ↓ ${fmtSpeed(heroDl.download_speed_bps)} · ${heroDl.peers_live || 0} peers</div>
                  </div>
                ` : ""}
              </div>
              <div style="display:flex;gap:8px;margin-top:14px;flex-wrap:wrap;">
                ${heroInst ? `
                  <button class="btn btn-emerald" data-glaunch="${esc(hero.id)}">${SVG.play}<span>JOGAR</span></button>
                  <button class="btn" data-gach="${esc(hero.id)}" data-gach-title="${esc(hero.title)}">${SVG.trophy}<span>Conquistas</span></button>
                  <button class="btn" data-gpickexe="${esc(hero.id)}">${SVG.sliders}<span>Selecionar .exe</span></button>
                  <button class="btn" data-gfolder="${esc(hero.id)}">${SVG.folder}<span>Abrir Pasta</span></button>
                  <button class="btn btn-danger" data-guninstall="${esc(hero.id)}">Desinstalar</button>
                ` : heroDl && ["downloading", "fetching"].includes(heroDl.state) ? `
                  <button class="btn btn-emerald" data-gdlmodal="${esc(hero.id)}">${SVG.download}<span>Ver Progresso</span></button>
                  <button class="btn" data-gpause="${esc(hero.id)}">${SVG.pause}<span>Pausar</span></button>
                  <button class="btn" data-gach="${esc(hero.id)}" data-gach-title="${esc(hero.title)}">${SVG.trophy}<span>Conquistas</span></button>
                  <button class="btn btn-danger" data-gcancel="${esc(hero.id)}">Cancelar</button>
                ` : heroDl && heroDl.state === "paused" ? `
                  <button class="btn btn-emerald" data-gdlmodal="${esc(hero.id)}">${SVG.download}<span>Ver Progresso</span></button>
                  <button class="btn" data-gresume="${esc(hero.id)}">${SVG.play}<span>Retomar</span></button>
                  <button class="btn" data-gach="${esc(hero.id)}" data-gach-title="${esc(hero.title)}">${SVG.trophy}<span>Conquistas</span></button>
                  <button class="btn btn-danger" data-gcancel="${esc(hero.id)}">Cancelar</button>
                ` : `
                  <button class="btn btn-emerald" data-gstart="${esc(hero.id)}">${SVG.download}<span>INSTALAR AGORA</span></button>
                  <button class="btn" data-gach="${esc(hero.id)}" data-gach-title="${esc(hero.title)}">${SVG.trophy}<span>Conquistas</span></button>
                `}
              </div>
            </div>
          </section>

          <div class="gaming-grid">
            ${pageGames.map((g) => {
              const cached = state.greenCoverCache.get(g.id);
              const isInst = Boolean(gr.installed[g.id]);
              return `
                <article class="game-card" data-gselect="${esc(g.id)}" style="cursor:pointer;${hero.id === g.id ? "border-color:var(--emerald);" : ""}">
                  <div class="game-poster-wrap">
                    ${cached ? `<img class="game-poster-img" src="${cached}" alt="${esc(g.title)}" />` : `<div class="game-poster-fallback" data-gcover-slot="${esc(g.id)}"><div class="game-poster-monogram" style="color:var(--emerald)">${esc(initialsOf(g.title))}</div></div>`}
                    ${isInst ? `<span class="pill-badge ok" style="position:absolute;top:8px;left:8px;background:rgba(10,16,22,0.88);">INSTALADO</span>` : ""}
                  </div>
                  <div class="game-card-body">
                    <div class="game-card-title" title="${esc(g.title)}">${esc(g.title)}</div>
                    <div class="game-card-sub">${esc(g.size || g.author || g.genre)}</div>
                  </div>
                </article>
              `;
            }).join("")}
          </div>

          ${totalPages > 1 ? `
            <div style="display:flex;justify-content:center;align-items:center;gap:12px;">
              <button class="btn" id="btn-gr-prev" ${state.greenPage === 0 ? "disabled" : ""}>Anterior</button>
              <span style="font-family:var(--font-mono);color:var(--text-secondary);">Página ${state.greenPage + 1} de ${totalPages} (${filtered.length} jogos)</span>
              <button class="btn" id="btn-gr-next" ${state.greenPage + 1 >= totalPages ? "disabled" : ""}>Próxima</button>
            </div>
          ` : ""}
        ` : `
          <section class="cinema-hero green-store-hero">
            <div>
              <div class="hero-eyebrow">${SVG.gamepad}<span>GREEN GAMES · EMBEDDED BIT-TORRENT ENGINE</span></div>
              <div class="hero-headline">Sua Loja Oficial com Conquistas Automáticas</div>
              <div class="hero-desc">${esc(gr.last_sync_status || "Conectado ao Catálogo Oficial Green Cloud. Clique para sincronizar os jogos disponíveis.")}</div>
              <div style="display:flex;gap:10px;margin-top:16px;">
                <button class="btn btn-emerald" id="btn-gr-cloud-empty">${SVG.refresh}<span>${gr.syncing ? "Sincronizando..." : "Sincronizar Catálogo Cloud"}</span></button>
                <button class="btn" id="btn-gr-go-src">${SVG.folder}<span>Pasta & Cloud</span></button>
              </div>
            </div>
          </section>
        `}
      `;

      // Lazy fetch covers for visible page + hero
      setTimeout(() => {
        const targets = hero ? [hero, ...pageGames] : pageGames;
        targets.slice(0, 14).forEach(async (g) => {
          if (state.greenCoverCache.has(g.id)) return;
          const uri = await invoke("green_get_cover_cmd", { gameId: g.id, title: g.title, coverUrl: g.cover_url || "" });
          if (uri) {
            state.greenCoverCache.set(g.id, uri);
            const slot = ws.querySelector(`[data-gcover-slot="${CSS.escape(g.id)}"]`);
            if (slot) slot.outerHTML = `<img class="game-poster-img" src="${uri}" alt="${esc(g.title)}" />`;
            const hSlot = ws.querySelector(`[data-gcover-hero="${CSS.escape(g.id)}"]`);
            if (hSlot) hSlot.innerHTML = `<img src="${uri}" alt="${esc(g.title)}" />`;
          }
        });
      }, 30);
    }

    ws.innerHTML = `
      <div class="split-layout">
        <aside class="side-nav">
          <div class="side-group-title">Green Games</div>
          <button class="side-item ${state.greenSubtab === "store" ? "active-green" : ""}" data-gr-tab="store">${SVG.gamepad}<span>Loja & Catálogo</span><span class="side-badge">${allGames.length}</span></button>
          <button class="side-item ${state.greenSubtab === "achievements" ? "active-green" : ""}" data-gr-tab="achievements">${SVG.trophy}<span>Conquistas</span>${totalAchAll > 0 ? `<span class="side-badge">${totalAchUnlocked}/${totalAchAll}</span>` : ""}</button>
          <button class="side-item ${state.greenSubtab === "downloads" ? "active-green" : ""}" data-gr-tab="downloads">${SVG.download}<span>Downloads</span>${activeDlCount ? `<span class="side-badge">${activeDlCount}</span>` : ""}</button>
          <button class="side-item ${state.greenSubtab === "sources" ? "active-green" : ""}" data-gr-tab="sources">${SVG.folder}<span>Pasta & Cloud</span></button>
          <div style="margin-top:auto;" class="card">
            <div class="stat-label">BitTorrent Engine</div>
            <div style="font-size:12px;color:var(--text-secondary);margin-top:6px;">${Object.keys(gr.installed || {}).length} instalado(s)</div>
            ${activeDlCount > 0 ? `<div style="font-family:var(--font-mono);color:var(--emerald);font-size:12px;margin-top:4px;">↓ ${fmtSpeed(totalDownBps)} · ${activeDlCount} ativo(s)</div>` : ""}
          </div>
        </aside>
        <div class="main-scroll">${bodyHtml}</div>
      </div>
    `;

    ws.querySelectorAll("[data-gr-tab]").forEach((b) => {
      b.onclick = async () => {
        state.greenSubtab = b.dataset.grTab;
        if (state.greenSubtab === "achievements" && selectedGame) {
          state.greenAchGameId = selectedGame.id;
          await refreshGreenAchievements(selectedGame.id, selectedGame.title);
        }
        renderWorkspace();
      };
    });
    ws.querySelectorAll("[data-gselect]").forEach((c) => { c.onclick = () => { state.greenSelectedId = c.dataset.gselect; renderWorkspace(); }; });
    ws.querySelectorAll("[data-gach]").forEach((b) => {
      b.onclick = async () => {
        state.greenAchGameId = b.dataset.gach;
        state.greenSubtab = "achievements";
        await refreshGreenAchievements(b.dataset.gach, b.dataset.gachTitle || "");
        renderWorkspace();
      };
    });
    ws.querySelectorAll("[data-ach-filter]").forEach((b) => {
      b.onclick = () => { state.greenAchFilter = b.dataset.achFilter; renderWorkspace(); };
    });
    const achSel = document.getElementById("gr-ach-select");
    if (achSel) achSel.onchange = async () => {
      const g = allGames.find((x) => x.id === achSel.value);
      if (g) {
        state.greenAchGameId = g.id;
        await refreshGreenAchievements(g.id, g.title);
        renderWorkspace();
      }
    };
    const achSyncBtn = document.getElementById("btn-gr-ach-sync");
    if (achSyncBtn && selectedGame) achSyncBtn.onclick = async () => {
      const snap = await invoke("green_sync_achievements_cmd", { gameId: selectedGame.id, title: selectedGame.title });
      if (snap) state.greenAch = snap;
      await refreshGreen();
      renderWorkspace();
      toast("Saves verificados e conquistas sincronizadas.");
    };

    ws.querySelectorAll("[data-gstart]").forEach((b) => {
      b.onclick = () => {
        const g = allGames.find((x) => x.id === b.dataset.gstart);
        if (g) openGreenInstallModal(g);
      };
    });
    ws.querySelectorAll("[data-gdlmodal]").forEach((b) => {
      b.onclick = () => openGreenDownloadModal(b.dataset.gdlmodal);
    });
    ws.querySelectorAll("[data-gpickexe]").forEach((b) => {
      b.onclick = async () => {
        const inst = (gr.installed || {})[b.dataset.gpickexe];
        const chosen = await invoke("pick_exe_file_cmd", { initialDir: inst?.install_dir || null });
        if (!chosen) return;
        try {
          await invoke("green_set_exe_cmd", { gameId: b.dataset.gpickexe, exePath: chosen });
          await refreshGreen();
          await loadGames();
          toast("Executável do jogo atualizado.");
        } catch (err) { toast(String(err), true); }
      };
    });
    ws.querySelectorAll("[data-gpause]").forEach((b) => { b.onclick = async () => { await invoke("green_pause_download_cmd", { gameId: b.dataset.gpause }); await refreshGreen(); renderWorkspace(); }; });
    ws.querySelectorAll("[data-gresume]").forEach((b) => { b.onclick = async () => { await invoke("green_resume_download_cmd", { gameId: b.dataset.gresume }); await refreshGreen(); renderWorkspace(); }; });
    ws.querySelectorAll("[data-gcancel]").forEach((b) => { b.onclick = async () => { await invoke("green_cancel_download_cmd", { gameId: b.dataset.gcancel, deleteFiles: true }); await refreshGreen(); renderWorkspace(); }; });
    ws.querySelectorAll("[data-glaunch]").forEach((b) => { b.onclick = async () => { try { await invoke("green_launch_cmd", { gameId: b.dataset.glaunch }); toast("Iniciando jogo..."); } catch (e) { toast(String(e), true); } }; });
    ws.querySelectorAll("[data-gfolder]").forEach((b) => { b.onclick = () => invoke("green_open_folder_cmd", { gameId: b.dataset.gfolder }); });
    ws.querySelectorAll("[data-guninstall]").forEach((b) => { b.onclick = async () => { await invoke("green_uninstall_cmd", { gameId: b.dataset.guninstall }); await refreshGreen(); await loadGames(); renderWorkspace(); toast("Jogo removido."); }; });

    const gSearch = document.getElementById("gr-search");
    if (gSearch) gSearch.oninput = (e) => {
      state.greenSearch = e.target.value;
      state.greenPage = 0;
      renderWorkspace();
      const el = document.getElementById("gr-search");
      if (el) { el.focus(); el.setSelectionRange(el.value.length, el.value.length); }
    };

    const syncCloud = async () => { await invoke("green_sync_cloud_cmd"); await refreshGreen(); renderWorkspace(); };
    const topSync = document.getElementById("btn-gr-sync-top");
    if (topSync) topSync.onclick = syncCloud;
    const cloudBtn = document.getElementById("btn-gr-cloud") || document.getElementById("btn-gr-cloud-empty");
    if (cloudBtn) cloudBtn.onclick = syncCloud;
    const goSrc = document.getElementById("btn-gr-go-src");
    if (goSrc) goSrc.onclick = () => { state.greenSubtab = "sources"; renderWorkspace(); };
    const dirBtn = document.getElementById("btn-gr-dir");
    if (dirBtn) dirBtn.onclick = async () => { await invoke("green_set_download_dir_cmd", { dir: document.getElementById("gr-dir-inp").value }); await refreshGreen(); toast("Pasta de downloads salva."); };
    const openDir = document.getElementById("btn-gr-open-dir");
    if (openDir) openDir.onclick = () => invoke("open_folder_cmd", { path: gr.download_dir });

    const prev = document.getElementById("btn-gr-prev");
    if (prev) prev.onclick = () => { state.greenPage = Math.max(0, state.greenPage - 1); renderWorkspace(); };
    const next = document.getElementById("btn-gr-next");
    if (next) next.onclick = () => { state.greenPage += 1; renderWorkspace(); };
  }

  // ---------------- Green Games Pre-Install & Cinema Download Modals ----------------
  async function openGreenInstallModal(game, demoDrives = null) {
    const gr = state.green || {};
    const cover = state.greenCoverCache.get(game.id);
    const drives = demoDrives || (await invoke("list_drives_cmd")) || [];
    let selectedDir = gr.download_dir || (drives[0]?.default_green_dir || "C:\\GreenGames");
    let requiredBytes = parseSizeText(game.size);
    let requiredLabel = requiredBytes > 0 ? fmtBytes(requiredBytes) : (game.size || "Verificando no magnet...");
    let fileCount = 0;
    let probingMagnet = !demoDrives;
    let magnetVerified = false;
    let currentFreeBytes = 0;
    let currentTotalBytes = 0;

    const resolveSpaceForDir = async (dir) => {
      const matched = drives.find((d) => dir.toUpperCase().startsWith(d.letter.toUpperCase()));
      if (matched) {
        currentFreeBytes = matched.free_bytes;
        currentTotalBytes = matched.total_bytes;
      } else if (!demoDrives) {
        const sp = await invoke("check_path_space_cmd", { path: dir });
        if (sp && sp.ok) {
          currentFreeBytes = sp.free_bytes;
          currentTotalBytes = sp.total_bytes;
        }
      }
    };
    await resolveSpaceForDir(selectedDir);

    const draw = () => {
      const hasEnough = requiredBytes === 0 || currentFreeBytes === 0 || currentFreeBytes >= requiredBytes;
      const afterBytes = Math.max(0, currentFreeBytes - requiredBytes);
      const deficitBytes = Math.max(0, requiredBytes - currentFreeBytes);

      showModal(`
        <div class="install-modal-head">
          <div class="install-modal-poster">
            ${cover ? `<img src="${cover}" alt="${esc(game.title)}" />` : `<div class="game-poster-monogram" style="color:var(--emerald);font-size:22px;">${esc(initialsOf(game.title))}</div>`}
          </div>
          <div style="flex:1;min-width:0;">
            <div style="display:flex;gap:6px;flex-wrap:wrap;margin-bottom:5px;">
              <span class="pill-badge ok">${magnetVerified ? "TAMANHO VERIFICADO NO MAGNET" : probingMagnet ? "VERIFICANDO MAGNET..." : "TAMANHO DO CATÁLOGO"}</span>
              ${fileCount > 0 ? `<span class="pill-badge">${fileCount} arquivo(s)</span>` : ""}
            </div>
            <h3 style="font-size:18px;font-weight:800;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(game.title)}</h3>
            <div style="font-size:12.5px;color:var(--text-secondary);margin-top:3px;">
              Espaço necessário: <strong style="color:var(--text-primary);font-family:var(--font-mono);">${esc(requiredLabel)}</strong>
            </div>
          </div>
        </div>

        ${drives.length > 0 ? `
          <div>
            <div class="stat-label" style="margin-bottom:6px;">Escolha o Disco de Instalação</div>
            <div class="drive-grid">
              ${drives.map((d) => {
                const isSel = selectedDir.toUpperCase().startsWith(d.letter.toUpperCase());
                const low = requiredBytes > 0 && d.free_bytes < requiredBytes;
                const usedPct = d.total_bytes > 0 ? Math.min(100, Math.round(((d.total_bytes - d.free_bytes) / d.total_bytes) * 100)) : 0;
                return `
                  <div class="drive-card ${isSel ? "selected" : ""} ${low ? "low-space" : ""}" data-pick-drive="${esc(d.default_green_dir)}">
                    <div class="drive-card-top">
                      <span>Disco ${esc(d.letter)}</span>
                      <span style="font-size:10.5px;font-family:var(--font-mono);color:${low ? "var(--danger)" : "var(--emerald)"};">${esc(d.free_label)} livre</span>
                    </div>
                    <div class="progress-track" style="height:5px;"><div class="progress-fill ${low ? "" : "green"}" style="width:${usedPct}%;${low ? "background:var(--danger);" : ""}"></div></div>
                    <div style="font-size:10px;color:var(--text-muted);font-family:var(--font-mono);">Total: ${esc(d.total_label)}</div>
                  </div>
                `;
              }).join("")}
            </div>
          </div>
        ` : ""}

        <div>
          <div class="stat-label" style="margin-bottom:6px;">Pasta de Destino</div>
          <div style="display:flex;gap:8px;">
            <input id="inst-dir-inp" class="input-field" value="${esc(selectedDir)}" />
            <button class="btn" id="inst-pick-dir">${SVG.folder}<span>Procurar</span></button>
          </div>
        </div>

        ${currentFreeBytes > 0 ? `
          <div class="space-check-banner ${hasEnough ? "ok" : "err"}">
            <div>
              <strong>${hasEnough ? "Espaço suficiente no disco selecionado" : "Espaço insuficiente neste disco!"}</strong>
              <div style="font-size:11px;opacity:0.9;margin-top:2px;font-family:var(--font-mono);">
                ${hasEnough
                  ? `Disponível: ${fmtBytes(currentFreeBytes)} · Após instalar: ~${fmtBytes(afterBytes)} livres`
                  : `Disponível: ${fmtBytes(currentFreeBytes)} · Faltam ${fmtBytes(deficitBytes)} — escolha outro disco acima.`}
              </div>
            </div>
          </div>
        ` : ""}

        <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:4px;">
          <button class="btn" id="inst-cancel">Cancelar</button>
          <button class="btn btn-emerald" id="inst-confirm" ${hasEnough ? "" : "disabled"}>${SVG.download}<span>Iniciar Instalação</span></button>
        </div>
      `, (root) => {
        root.querySelectorAll("[data-pick-drive]").forEach((card) => {
          card.onclick = async () => {
            selectedDir = card.dataset.pickDrive;
            await resolveSpaceForDir(selectedDir);
            draw();
          };
        });
        const dirInp = document.getElementById("inst-dir-inp");
        if (dirInp) dirInp.onchange = async () => {
          selectedDir = dirInp.value.trim() || selectedDir;
          await resolveSpaceForDir(selectedDir);
          draw();
        };
        const pickDirBtn = document.getElementById("inst-pick-dir");
        if (pickDirBtn) pickDirBtn.onclick = async () => {
          const picked = await invoke("pick_folder_cmd", { initialDir: selectedDir });
          if (picked) {
            selectedDir = picked;
            await resolveSpaceForDir(selectedDir);
            draw();
          }
        };
        document.getElementById("inst-cancel").onclick = closeModal;
        const confirmBtn = document.getElementById("inst-confirm");
        if (confirmBtn) confirmBtn.onclick = async () => {
          const finalDir = (document.getElementById("inst-dir-inp")?.value || selectedDir).trim();
          await invoke("green_start_download_to_cmd", { gameId: game.id, downloadDir: finalDir || null });
          await refreshGreen();
          renderWorkspace();
          openGreenDownloadModal(game.id);
        };
      }, true);
    };

    draw();

    // Live magnet metadata probe in background to get exact file size & file count
    if (probingMagnet) {
      try {
        const info = await invoke("green_inspect_magnet_cmd", { gameId: game.id });
        probingMagnet = false;
        if (info && info.total_bytes > 0) {
          requiredBytes = info.total_bytes;
          requiredLabel = info.total_label || fmtBytes(info.total_bytes);
          fileCount = info.file_count || 0;
          magnetVerified = Boolean(info.from_magnet);
        }
        // Only redraw if modal is still open on this game
        if (document.getElementById("inst-dir-inp")) draw();
      } catch (_) {
        probingMagnet = false;
        if (document.getElementById("inst-dir-inp")) draw();
      }
    }
  }

  function openGreenDownloadModal(gameId, demoDl = null) {
    state.greenDlModalGameId = gameId;
    const gr = state.green || { downloads: {}, games: [] };
    const dl = demoDl || (gr.downloads || {})[gameId];
    const game = (gr.games || []).find((g) => g.id === gameId) || { id: gameId, title: dl?.title || gameId };
    const cover = state.greenCoverCache.get(gameId);
    const st = dl?.state || "fetching";
    const pct = Math.min(100, dl?.progress_pct || 0);
    const stateLabel =
      st === "completed" ? "INSTALAÇÃO CONCLUÍDA" :
      st === "downloading" ? "BAIXANDO VIA BITTORRENT" :
      st === "paused" ? "DOWNLOAD PAUSADO" :
      st === "error" ? "ERRO NO DOWNLOAD" :
      "CONECTANDO PEERS & METADATA...";

    showModal(`
      <div class="dl-modal-hero">
        <div class="install-modal-poster">
          ${cover ? `<img src="${cover}" alt="${esc(game.title)}" />` : `<div class="game-poster-monogram" style="color:var(--emerald);font-size:22px;">${esc(initialsOf(game.title))}</div>`}
        </div>
        <div style="flex:1;min-width:0;">
          <span class="pill-badge ${st === "error" ? "danger" : st === "paused" ? "warn" : "ok"}" id="dlm-badge">${stateLabel}</span>
          <h3 style="font-size:18px;font-weight:800;margin-top:6px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(game.title)}</h3>
          <div style="font-size:11px;font-family:var(--font-mono);color:var(--text-muted);margin-top:3px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;" id="dlm-dir">${esc(dl?.output_dir || "")}</div>
        </div>
        <div class="dl-modal-pct" id="dlm-pct">${pct.toFixed(1)}%</div>
      </div>

      <div>
        <div class="dl-progress-glow">
          <div class="dl-progress-glow-fill" id="dlm-bar" style="width:${pct}%"></div>
        </div>
        ${st === "error" && dl?.error ? `<div class="space-check-banner err" style="margin-top:10px;">${esc(dl.error)}</div>` : ""}
      </div>

      <div class="dl-metrics-grid">
        <div class="dl-metric-card">
          <span class="dl-metric-lbl">Velocidade</span>
          <span class="dl-metric-val" id="dlm-speed" style="color:var(--emerald);">↓ ${fmtSpeed(dl?.download_speed_bps || 0)}</span>
        </div>
        <div class="dl-metric-card">
          <span class="dl-metric-lbl">Progresso</span>
          <span class="dl-metric-val" id="dlm-bytes">${fmtBytes(dl?.progress_bytes || 0)} / ${dl?.total_bytes ? fmtBytes(dl.total_bytes) : "--"}</span>
        </div>
        <div class="dl-metric-card">
          <span class="dl-metric-lbl">Peers</span>
          <span class="dl-metric-val" id="dlm-peers">${dl?.peers_live || 0} / ${dl?.peers_seen || 0}</span>
        </div>
        <div class="dl-metric-card">
          <span class="dl-metric-lbl">Tempo Restante</span>
          <span class="dl-metric-val" id="dlm-eta">${fmtEta(dl?.eta_secs)}</span>
        </div>
      </div>

      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;margin-top:4px;">
        <div style="display:flex;gap:8px;">
          ${st === "completed" ? `
            <button class="btn btn-emerald" id="dlm-play">${SVG.play}<span>JOGAR AGORA</span></button>
            <button class="btn" id="dlm-folder">${SVG.folder}<span>Abrir Pasta</span></button>
          ` : st === "paused" ? `
            <button class="btn btn-emerald" id="dlm-resume">${SVG.play}<span>Retomar</span></button>
            <button class="btn btn-danger" id="dlm-cancel">Cancelar</button>
          ` : `
            <button class="btn" id="dlm-pause">${SVG.pause}<span>Pausar</span></button>
            <button class="btn btn-danger" id="dlm-cancel">Cancelar</button>
          `}
        </div>
        <button class="btn" id="dlm-bg">Continuar em 2º Plano</button>
      </div>
    `, () => {
      const bgBtn = document.getElementById("dlm-bg");
      if (bgBtn) bgBtn.onclick = closeModal;
      const pauseBtn = document.getElementById("dlm-pause");
      if (pauseBtn) pauseBtn.onclick = async () => { await invoke("green_pause_download_cmd", { gameId }); await refreshGreen(); openGreenDownloadModal(gameId); renderWorkspace(); };
      const resumeBtn = document.getElementById("dlm-resume");
      if (resumeBtn) resumeBtn.onclick = async () => { await invoke("green_resume_download_cmd", { gameId }); await refreshGreen(); openGreenDownloadModal(gameId); renderWorkspace(); };
      const cancelBtn = document.getElementById("dlm-cancel");
      if (cancelBtn) cancelBtn.onclick = async () => { await invoke("green_cancel_download_cmd", { gameId, deleteFiles: true }); closeModal(); await refreshGreen(); renderWorkspace(); toast("Download cancelado."); };
      const playBtn = document.getElementById("dlm-play");
      if (playBtn) playBtn.onclick = async () => { try { await invoke("green_launch_cmd", { gameId }); closeModal(); toast("Iniciando jogo..."); } catch (e) { toast(String(e), true); } };
      const folderBtn = document.getElementById("dlm-folder");
      if (folderBtn) folderBtn.onclick = () => invoke("green_open_folder_cmd", { gameId });
    }, true);
  }

  function patchGreenDownloadModalLive() {
    const gid = state.greenDlModalGameId;
    if (!gid) return;
    const dl = (state.green?.downloads || {})[gid];
    if (!dl) return;
    const pctEl = document.getElementById("dlm-pct");
    if (!pctEl) return;
    const pct = Math.min(100, dl.progress_pct || 0);
    pctEl.textContent = `${pct.toFixed(1)}%`;
    const bar = document.getElementById("dlm-bar");
    if (bar) bar.style.width = `${pct}%`;
    const spd = document.getElementById("dlm-speed");
    if (spd) spd.textContent = `↓ ${fmtSpeed(dl.download_speed_bps || 0)}`;
    const by = document.getElementById("dlm-bytes");
    if (by) by.textContent = `${fmtBytes(dl.progress_bytes || 0)} / ${dl.total_bytes ? fmtBytes(dl.total_bytes) : "--"}`;
    const pr = document.getElementById("dlm-peers");
    if (pr) pr.textContent = `${dl.peers_live || 0} / ${dl.peers_seen || 0}`;
    const eta = document.getElementById("dlm-eta");
    if (eta) eta.textContent = fmtEta(dl.eta_secs);
    const badge = document.getElementById("dlm-badge");
    if (badge) {
      badge.textContent =
        dl.state === "completed" ? "INSTALAÇÃO CONCLUÍDA" :
        dl.state === "downloading" ? "BAIXANDO VIA BITTORRENT" :
        dl.state === "paused" ? "DOWNLOAD PAUSADO" :
        dl.state === "error" ? "ERRO NO DOWNLOAD" :
        "CONECTANDO PEERS & METADATA...";
    }
    if (dl.state === "completed" && !document.getElementById("dlm-play")) {
      loadGames();
      openGreenDownloadModal(gid);
    }
  }

  // ---------------- Master Router & Data Refresh ----------------
  function renderWorkspace() {
    const ws = document.getElementById("workspace");
    if (!ws) return;
    if (state.activeTab === "gaming") renderGaming(ws);
    else if (state.activeTab === "optimization") renderOptimization(ws);
    else if (state.activeTab === "speake") renderSpeake(ws);
    else if (state.activeTab === "shield") renderShield(ws);
    else if (state.activeTab === "greengames") renderGreenGames(ws);
  }

  async function refreshOverview() {
    const ov = await invoke("get_system_overview");
    if (ov) { state.overview = ov; patchLiveTelemetry(); }
  }

  async function loadGames() {
    const res = await invoke("get_games");
    if (res) {
      state.gamesScanning = res.scanning;
      state.games = res.games || [];
      if (state.activeTab === "gaming") renderWorkspace();
    }
  }

  async function loadOptSubtabData() {
    if (state.optSubtab === "dashboard" || state.optSubtab === "catalog") {
      if (state.tweaks.length === 0) state.tweaks = (await invoke("list_tweaks")) || [];
    } else if (state.optSubtab === "exterminator") {
      state.exterminator = (await invoke("list_exterminator")) || [];
    } else if (state.optSubtab === "cleaner") {
      state.cleaner = (await invoke("scan_cleaner_cmd")) || [];
    } else if (state.optSubtab === "gpu") {
      state.gpuInfo = await invoke("get_gpu_info");
    } else if (state.optSubtab === "snapshots") {
      state.snapshots = (await invoke("list_snapshots_cmd")) || [];
    }
  }

  async function pollProfileProgress() {
    const p = await invoke("get_profile_progress");
    if (p) {
      state.profileProgress = p;
      if (state.activeTab === "optimization" && state.optSubtab === "dashboard") renderWorkspace();
      if (p.running) setTimeout(pollProfileProgress, 350);
      else { state.tweaks = (await invoke("list_tweaks")) || []; renderWorkspace(); }
    }
  }

  async function refreshSpeake() { const s = await invoke("speake_snapshot_cmd"); if (s) state.speake = s; }
  async function refreshShield() { const s = await invoke("shield_snapshot_cmd"); if (s) state.shield = s; }
  async function refreshGreen() { const s = await invoke("green_snapshot_cmd"); if (s) state.green = s; }
  async function refreshGreenAchievements(gameId, title) {
    if (!gameId) return;
    const snap = await invoke("green_get_achievements_cmd", { gameId, title: title || "" });
    if (snap) state.greenAch = snap;
  }

  // ---------------- Titlebar & Window Controls ----------------
  document.querySelectorAll(".nav-tab").forEach((btn) => {
    btn.onclick = async () => {
      document.querySelectorAll(".nav-tab").forEach((x) => x.classList.remove("active"));
      btn.classList.add("active");
      state.activeTab = btn.dataset.tab;
      if (state.activeTab === "gaming") await loadGames();
      else if (state.activeTab === "optimization") await loadOptSubtabData();
      else if (state.activeTab === "speake") await refreshSpeake();
      else if (state.activeTab === "shield") await refreshShield();
      else if (state.activeTab === "greengames") await refreshGreen();
      renderWorkspace();
    };
  });

  document.getElementById("btn-min").onclick = () => currentWin()?.minimize();
  document.getElementById("btn-max").onclick = () => currentWin()?.toggleMaximize();
  document.getElementById("btn-close").onclick = () => invoke("window_hide_to_tray");

  document.getElementById("btn-update").onclick = async () => {
    const dot = document.getElementById("update-dot");
    dot.className = "update-dot checking";
    const res = await invoke("check_update_cmd");
    if (!res) { dot.className = "update-dot"; return; }
    if (res.status === "update_available") {
      dot.className = "update-dot available";
      const hasExe = res.has_exe !== false && String(res.asset_url || "").toLowerCase().endsWith(".exe");
      showModal(`
        <h3 style="font-size:16px;font-weight:800;">Nova versão disponível (${esc(res.remote_version)})</h3>
        <p style="color:var(--text-secondary);">Versão atual: v${esc(res.local_version)}. ${hasExe ? "Deseja baixar, substituir o executável e reiniciar agora?" : "O executável desta release ainda está sendo compilado no GitHub Actions. Aguarde ~1 minuto ou abra a página da release."}</p>
        <div id="u-status" style="font-size:12px;color:var(--emerald);min-height:16px;"></div>
        <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:8px;">
          <button class="btn" id="u-close">Depois</button>
          ${hasExe
            ? `<button class="btn btn-emerald" id="u-apply">Baixar & Atualizar</button>`
            : `<button class="btn btn-primary" id="u-open">Abrir no GitHub</button>`}
        </div>
      `, () => {
        document.getElementById("u-close").onclick = closeModal;
        const openBtn = document.getElementById("u-open");
        if (openBtn) openBtn.onclick = () => { invoke("open_external_url_cmd", { url: res.release_url }); closeModal(); };
        const applyBtn = document.getElementById("u-apply");
        if (applyBtn) applyBtn.onclick = async () => {
          applyBtn.disabled = true;
          applyBtn.textContent = "Baixando...";
          const stEl = document.getElementById("u-status");
          if (stEl) stEl.textContent = "Baixando novo gg-opt.exe do GitHub... o app será reiniciado automaticamente.";
          try {
            const msg = await invoke("apply_update_cmd", { assetUrl: res.asset_url });
            toast(msg || "Atualizando e reiniciando...");
          } catch (e) {
            applyBtn.disabled = false;
            applyBtn.textContent = "Baixar & Atualizar";
            if (stEl) { stEl.style.color = "var(--danger)"; stEl.textContent = String(e); }
            toast(String(e), true);
          }
        };
      });
    } else if (res.status === "up_to_date") {
      dot.className = "update-dot";
      toast(`GG-OPT já está atualizado (${res.remote_version}).`);
    } else {
      dot.className = "update-dot";
      toast(res.message || "Falha ao verificar atualizações.", true);
    }
  };

  // ---------------- Boot & Live Timers ----------------
  async function boot() {
    const params = new URLSearchParams(window.location.search);
    const reqTab = params.get("tab");
    if (reqTab && ["optimization", "gaming", "speake", "shield", "greengames"].includes(reqTab)) {
      state.activeTab = reqTab;
      document.querySelectorAll(".nav-tab").forEach((x) => {
        x.classList.toggle("active", x.dataset.tab === reqTab);
      });
    }
    const reqSub = params.get("subtab");
    if (reqTab === "greengames" && reqSub && ["store", "achievements", "downloads", "sources"].includes(reqSub)) {
      state.greenSubtab = reqSub;
    }
    renderWorkspace();
    const demoMode = params.get("demo");
    if (demoMode === "install") {
      openGreenInstallModal(
        { id: "lake-ville", title: "Lake Ville: Director's Cut", size: "48.6 GB" },
        [
          { letter: "C:", free_bytes: 28 * 1024 ** 3, total_bytes: 256 * 1024 ** 3, free_label: "28.0 GB", total_label: "256.0 GB", default_green_dir: "C:\\Users\\Player\\GreenGames" },
          { letter: "D:", free_bytes: 412 * 1024 ** 3, total_bytes: 1000 * 1024 ** 3, free_label: "412.0 GB", total_label: "1000.0 GB", default_green_dir: "D:\\GreenGames" },
        ]
      );
    } else if (demoMode === "downloading") {
      openGreenDownloadModal("lake-ville", {
        game_id: "lake-ville",
        title: "Lake Ville: Director's Cut",
        state: "downloading",
        progress_bytes: 21.4 * 1024 ** 3,
        total_bytes: 48.6 * 1024 ** 3,
        progress_pct: 44.0,
        download_speed_bps: 38.4 * 1024 * 1024,
        peers_live: 19,
        peers_seen: 47,
        eta_secs: 725,
        output_dir: "D:\\GreenGames\\lake-ville",
      });
    }
    await refreshOverview();
    await loadGames();
    setTimeout(loadGames, 1800);

    setInterval(refreshOverview, 800);
    // Global live Steam-style Achievement Unlock Toast poller (works on any tab)
    setInterval(async () => {
      const toasts = await invoke("green_poll_achievement_toasts_cmd");
      if (Array.isArray(toasts) && toasts.length > 0) {
        toasts.forEach((t) => showAchievementToast(t));
        if (state.activeTab === "greengames" && state.greenSubtab === "achievements" && state.greenAchGameId) {
          const g = (state.green?.games || []).find((x) => x.id === state.greenAchGameId);
          if (g) {
            await refreshGreenAchievements(g.id, g.title);
            renderWorkspace();
          }
        }
      }
    }, 2500);
    setInterval(async () => {
      if (
        state.activeTab === "speake" &&
        !state.speakeRec &&
        !state.speakeAudioEl &&
        !document.activeElement?.matches("input,select")
      ) {
        await refreshSpeake();
        const sig = JSON.stringify({
          c: state.speake?.call,
          r: (state.speake?.requests || []).length,
          f: (state.speake?.friends || []).map((x) => [x.id, x.online, (x.messages || []).length, x.unread]),
        });
        if (sig !== state.lastSpeakeSig) {
          state.lastSpeakeSig = sig;
          renderWorkspace();
        }
      } else if (state.activeTab === "shield" && state.shield?.scan?.running) {
        await refreshShield();
        renderWorkspace();
      } else if (state.activeTab === "greengames" && !document.activeElement?.matches("input,select")) {
        await refreshGreen();
        patchGreenDownloadModalLive();
        if (state.greenSubtab === "achievements" && state.greenAchGameId && state.greenAch?.loading) {
          const g = (state.green?.games || []).find((x) => x.id === state.greenAchGameId);
          if (g) {
            await refreshGreenAchievements(g.id, g.title);
            renderWorkspace();
          }
        } else if (state.greenSubtab === "downloads" || state.green?.syncing || Object.values(state.green?.downloads || {}).some((d) => ["downloading", "fetching"].includes(d.state))) {
          renderWorkspace();
        }
      } else if (state.greenDlModalGameId) {
        await refreshGreen();
        patchGreenDownloadModalLive();
      }
    }, 1500);
  }

  boot();
})();
