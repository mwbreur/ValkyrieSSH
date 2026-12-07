import { a7 as fallback, a4 as attr, a8 as attr_style, a9 as bind_props, aa as stringify, ab as attr_class, a5 as store_get, a6 as unsubscribe_stores, ac as ensure_array_like, e as escape_html, a3 as derived$1, ad as clsx } from "../../chunks/index.js";
import "@tauri-apps/api/core";
import { s as sessions, a as activeEntity, c as commands, b as theme, d as sessionTitle, e as sessionStatusDot, f as sessionLabel, g as sidebarCollapsed, p as palette, h as hosts, m as metricThresholds, r as resolveThreshold, l as lastError, j as maskText, k as streamerMode, n as streamerChordLabel, o as hostStatusDot, u as displayHostname, v as paletteItems, M as Modal, w as passphrasePrompt, x as settlePassphrase, y as passwordPrompt, z as displayLogin, A as settlePassword, B as evaluateMetricStatus, R as REVEALS_NOTHING, D as DEFAULT_THRESHOLD, C as onDestroy, E as dashboardView, F as clipboardPrefs, i as isMac, G as REFRESH_OPTIONS, H as refreshInterval, N as NOTIFICATION_TIMEOUT_OPTIONS, I as notificationTimeout, t as traySupport, J as trayBehavior, K as confirmQuit, L as formatBytes, O as formatDate, P as CANCELLED, Q as transferState, S as rootOf, T as markedEntries } from "../../chunks/Modal.js";
import { w as writable, d as derived, g as get } from "../../chunks/index2.js";
import "@tauri-apps/api/app";
import "@tauri-apps/api/path";
import "@tauri-apps/api/webview";
const statuses = writable(/* @__PURE__ */ new Map());
const metrics = writable(/* @__PURE__ */ new Map());
const metricHistory = writable(/* @__PURE__ */ new Map());
const services = writable(/* @__PURE__ */ new Map());
const tunnels = writable(/* @__PURE__ */ new Map());
const snippets = writable([]);
const snippetRun = writable(null);
function settle(run) {
  return run.dismissed && !run.entries.some((e) => e.pending) ? null : run;
}
function clearRun() {
  snippetRun.update((run) => run ? settle({ ...run, dismissed: true }) : run);
}
function spawnSession(kind, hostName) {
  const session = sessions.spawn(kind, hostName);
  activeEntity.activateSession(session.id);
  return session;
}
const keySetup = writable(null);
function dismissKeySetup() {
  keySetup.set(null);
}
const availableUpdate = writable(null);
async function clipboardWriteText(text) {
  const res = await commands.clipboardWriteText(text);
  if (res.status === "error") throw new Error(res.error.message);
}
async function answerPassword(requestId, password) {
  const res = await commands.answerPassword(requestId, password);
  if (res.status === "error") throw new Error(res.error.message);
}
function Logo($$renderer, $$props) {
  let size = fallback($$props["size"], 24);
  let color = fallback($$props["color"], "var(--accent)");
  let title = fallback($$props["title"], "ValkyrieSSH");
  $$renderer.push(`<img src="/valkyrie-icon.png"${attr("alt", title)}${attr("width", size)}${attr("height", size)} class="logo svelte-1l8nvlt" draggable="false"${attr_style(`--logo-size:${stringify(size)}px;`)}/>`);
  bind_props($$props, { size, color, title });
}
function Button($$renderer, $$props) {
  let {
    variant = "secondary",
    type = "button",
    disabled = false,
    title,
    onclick,
    children
  } = $$props;
  const variants = {
    primary: "bg-accent text-accent-fg px-7 py-2.5 hover:opacity-90 active:scale-[0.98]",
    secondary: "border border-strong text-fg px-7 py-2.5 hover:bg-accent hover:text-accent-fg",
    ghost: "text-muted px-4 py-2.5 hover:bg-surface-inset hover:text-fg",
    icon: "text-muted h-9 w-9 hover:bg-surface-inset hover:text-fg"
  };
  $$renderer.push(`<button${attr("type", type)}${attr("title", title)}${attr("disabled", disabled, true)}${attr("aria-label", title)}${attr_class(`inline-flex items-center justify-center gap-2 rounded-full text-sm font-medium transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus disabled:cursor-not-allowed disabled:opacity-50 ${stringify(variants[variant])}`)}>`);
  children($$renderer);
  $$renderer.push(`<!----></button>`);
}
function Chip($$renderer, $$props) {
  let { variant = "default", children } = $$props;
  const variants = {
    default: "bg-surface-inset text-fg",
    solid: "bg-accent text-accent-fg",
    outline: "border border-default text-muted"
  };
  $$renderer.push(`<span${attr_class(`inline-flex items-center rounded-full px-3 py-1 text-xs font-medium ${stringify(variants[variant])}`)}>`);
  children($$renderer);
  $$renderer.push(`<!----></span>`);
}
function Icon($$renderer, $$props) {
  let { name, size = 18, label } = $$props;
  $$renderer.push(`<svg${attr("width", size)}${attr("height", size)} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"${attr("role", label ? "img" : "presentation")}${attr("aria-label", label)}${attr("aria-hidden", label ? void 0 : "true")}>`);
  if (name === "sun") {
    $$renderer.push("<!--[0-->");
    $$renderer.push(`<circle cx="12" cy="12" r="4"></circle><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"></path>`);
  } else if (name === "moon") {
    $$renderer.push("<!--[1-->");
    $$renderer.push(`<path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"></path>`);
  } else if (name === "command") {
    $$renderer.push("<!--[2-->");
    $$renderer.push(`<path d="M18 3a3 3 0 0 0-3 3v12a3 3 0 0 0 3 3 3 3 0 0 0 3-3 3 3 0 0 0-3-3H6a3 3 0 0 0-3 3 3 3 0 0 0 3 3 3 3 0 0 0 3-3V6a3 3 0 0 0-3-3 3 3 0 0 0-3 3 3 3 0 0 0 3 3h12a3 3 0 0 0 3-3 3 3 0 0 0-3-3z"></path>`);
  } else if (name === "search") {
    $$renderer.push("<!--[3-->");
    $$renderer.push(`<circle cx="11" cy="11" r="7"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line>`);
  } else if (name === "eye") {
    $$renderer.push("<!--[4-->");
    $$renderer.push(`<path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"></path><circle cx="12" cy="12" r="3"></circle>`);
  } else if (name === "dashboard") {
    $$renderer.push("<!--[5-->");
    $$renderer.push(`<rect x="3" y="3" width="7" height="7" rx="1"></rect><rect x="14" y="3" width="7" height="7" rx="1"></rect><rect x="14" y="14" width="7" height="7" rx="1"></rect><rect x="3" y="14" width="7" height="7" rx="1"></rect>`);
  } else if (name === "snippets") {
    $$renderer.push("<!--[6-->");
    $$renderer.push(`<polyline points="8 8 4 12 8 16"></polyline><polyline points="16 8 20 12 16 16"></polyline>`);
  } else if (name === "sftp") {
    $$renderer.push("<!--[7-->");
    $$renderer.push(`<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"></path>`);
  } else if (name === "terminal") {
    $$renderer.push("<!--[8-->");
    $$renderer.push(`<polyline points="4 7 9 12 4 17"></polyline><line x1="12" y1="17" x2="20" y2="17"></line>`);
  } else if (name === "close") {
    $$renderer.push("<!--[9-->");
    $$renderer.push(`<line x1="6" y1="6" x2="18" y2="18"></line><line x1="18" y1="6" x2="6" y2="18"></line>`);
  } else if (name === "collapse") {
    $$renderer.push("<!--[10-->");
    $$renderer.push(`<polyline points="13 7 8 12 13 17"></polyline><polyline points="18 7 13 12 18 17"></polyline>`);
  } else if (name === "expand") {
    $$renderer.push("<!--[11-->");
    $$renderer.push(`<polyline points="11 7 16 12 11 17"></polyline><polyline points="6 7 11 12 6 17"></polyline>`);
  } else if (name === "check") {
    $$renderer.push("<!--[12-->");
    $$renderer.push(`<polyline points="20 6 9 17 4 12"></polyline>`);
  } else if (name === "save") {
    $$renderer.push("<!--[13-->");
    $$renderer.push(`<path d="M5 3h12l2 2v16H5z"></path><path d="M8 3v6h8V3"></path><rect x="8" y="14" width="8" height="5" rx="1"></rect>`);
  } else if (name === "play") {
    $$renderer.push("<!--[14-->");
    $$renderer.push(`<polygon points="6 4 20 12 6 20 6 4"></polygon>`);
  } else if (name === "edit") {
    $$renderer.push("<!--[15-->");
    $$renderer.push(`<path d="M12 20h9"></path><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4z"></path>`);
  } else if (name === "trash") {
    $$renderer.push("<!--[16-->");
    $$renderer.push(`<polyline points="3 6 5 6 21 6"></polyline><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path>`);
  } else if (name === "plus") {
    $$renderer.push("<!--[17-->");
    $$renderer.push(`<line x1="12" y1="5" x2="12" y2="19"></line><line x1="5" y1="12" x2="19" y2="12"></line>`);
  } else if (name === "folder") {
    $$renderer.push("<!--[18-->");
    $$renderer.push(`<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"></path>`);
  } else if (name === "file") {
    $$renderer.push("<!--[19-->");
    $$renderer.push(`<path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"></path><polyline points="14 3 14 9 20 9"></polyline>`);
  } else if (name === "upload") {
    $$renderer.push("<!--[20-->");
    $$renderer.push(`<path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"></path><polyline points="8 8 12 4 16 8"></polyline><line x1="12" y1="4" x2="12" y2="16"></line>`);
  } else if (name === "download") {
    $$renderer.push("<!--[21-->");
    $$renderer.push(`<path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"></path><polyline points="8 12 12 16 16 12"></polyline><line x1="12" y1="4" x2="12" y2="16"></line>`);
  } else if (name === "refresh") {
    $$renderer.push("<!--[22-->");
    $$renderer.push(`<polyline points="23 4 23 10 17 10"></polyline><polyline points="1 20 1 14 7 14"></polyline><path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15"></path>`);
  } else if (name === "key") {
    $$renderer.push("<!--[23-->");
    $$renderer.push(`<circle cx="8" cy="15" r="4"></circle><path d="M10.85 12.15 19 4"></path><path d="M18 5l2 2"></path><path d="M15 8l2 2"></path>`);
  } else if (name === "shield") {
    $$renderer.push("<!--[24-->");
    $$renderer.push(`<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"></path><polyline points="9 12 11 14 15 10"></polyline>`);
  } else if (name === "telegram") {
    $$renderer.push("<!--[25-->");
    $$renderer.push(`<line x1="22" y1="2" x2="11" y2="13"></line><polygon points="22 2 15 22 11 13 2 9 22 2"></polygon>`);
  } else if (name === "star") {
    $$renderer.push("<!--[26-->");
    $$renderer.push(`<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"></polygon>`);
  } else if (name === "settings") {
    $$renderer.push("<!--[27-->");
    $$renderer.push(`<circle cx="12" cy="12" r="3"></circle><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"></path>`);
  } else if (name === "tunnel") {
    $$renderer.push("<!--[28-->");
    $$renderer.push(`<path d="M8 3 4 7l4 4"></path><path d="M4 7h16"></path><path d="m16 21 4-4-4-4"></path><path d="M20 17H4"></path>`);
  } else if (name === "layers") {
    $$renderer.push("<!--[29-->");
    $$renderer.push(`<polygon points="12 2 2 7 12 12 22 7 12 2"></polygon><polyline points="2 17 12 22 22 17"></polyline><polyline points="2 12 12 17 22 12"></polyline>`);
  } else if (name === "chevron") {
    $$renderer.push("<!--[30-->");
    $$renderer.push(`<polyline points="6 9 12 15 18 9"></polyline>`);
  } else if (name === "grip") {
    $$renderer.push("<!--[31-->");
    $$renderer.push(`<circle cx="9" cy="6" r="1"></circle><circle cx="15" cy="6" r="1"></circle><circle cx="9" cy="12" r="1"></circle><circle cx="15" cy="12" r="1"></circle><circle cx="9" cy="18" r="1"></circle><circle cx="15" cy="18" r="1"></circle>`);
  } else {
    $$renderer.push("<!--[-1-->");
  }
  $$renderer.push(`<!--]--></svg>`);
}
const STATUS_TOKEN = {
  ok: "var(--status-ok)",
  warn: "var(--status-warn)",
  crit: "var(--status-crit)",
  off: "var(--status-off)",
  unknown: "var(--text-faint)"
};
function statusToken(status) {
  return STATUS_TOKEN[status];
}
function StatusDot($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    let { status, size = 8, label } = $$props;
    $$renderer2.push(`<span class="inline-block shrink-0 rounded-full" role="img"${attr("aria-label", label ?? status)}${attr_style(`width: ${stringify(size)}px; height: ${stringify(size)}px; background-color: ${stringify(statusToken(status))};`)}></span>`);
  });
}
function Surface($$renderer, $$props) {
  let { variant = "default", class: klass = "", children } = $$props;
  const variants = {
    default: "bg-surface border border-default",
    raised: "bg-surface-raised border border-default shadow-soft",
    inset: "bg-surface-inset"
  };
  $$renderer.push(`<div${attr_class(`rounded-2xl ${stringify(variants[variant])} ${stringify(klass)}`)}>`);
  children($$renderer);
  $$renderer.push(`<!----></div>`);
}
function ThemeToggle($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    Button($$renderer2, {
      variant: "icon",
      title: (
        // Sidebar-footer toggle (tech-gui.md §5.1): one press flips light↔dark. Sun while
        // dark (press → light), moon while light. Icon-only, so it survives collapse.
        store_get($$store_subs ??= {}, "$theme", theme) === "dark" ? "Switch to light theme" : "Switch to dark theme"
      ),
      onclick: () => theme.toggle(),
      children: ($$renderer3) => {
        Icon($$renderer3, {
          name: store_get($$store_subs ??= {}, "$theme", theme) === "dark" ? "sun" : "moon"
        });
      }
    });
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function createSupport() {
  const { subscribe, set } = writable(false);
  return {
    subscribe,
    open: () => set(true),
    close: () => set(false)
  };
}
const support = createSupport();
function Sidebar($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    const selectors = [
      { kind: "dashboard", label: "Dashboard", icon: "dashboard" },
      { kind: "snippets", label: "Snippets", icon: "snippets" }
    ];
    const spawners = [
      { kind: "sftp", label: "SFTP", icon: "sftp" },
      { kind: "terminal", label: "Terminal", icon: "terminal" }
    ];
    const rowState = (active) => active ? "bg-[var(--nav-active-bg)] text-fg border border-[var(--nav-active-border)] font-medium" : "border border-transparent text-muted hover:bg-surface-inset hover:text-fg";
    $$renderer2.push(`<aside class="col-start-1 row-start-1 flex h-full flex-col overflow-hidden border-r border-default bg-surface pt-[var(--titlebar-h)]"><header${attr_class(`flex items-center gap-2.5 px-3 py-4 ${store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed) ? "justify-center" : ""}`)}>`);
    if (!store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed)) {
      $$renderer2.push("<!--[0-->");
      Logo($$renderer2, { size: 28 });
      $$renderer2.push(`<!----> <span class="flex-1 truncate text-base font-bold tracking-wide">ValkyrieSSH</span>`);
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--> `);
    Button($$renderer2, {
      variant: "icon",
      title: store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed) ? "Expand sidebar (⌘B)" : "Collapse sidebar (⌘B)",
      onclick: () => sidebarCollapsed.toggle(),
      children: ($$renderer3) => {
        Icon($$renderer3, {
          name: store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed) ? "expand" : "collapse"
        });
      }
    });
    $$renderer2.push(`<!----></header> <nav class="flex min-h-0 flex-1 flex-col px-2 py-2"><ul class="shrink-0 space-y-1"><!--[-->`);
    const each_array = ensure_array_like(selectors);
    for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
      let sel = each_array[$$index];
      $$renderer2.push(`<li><button type="button"${attr_class(`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-sm transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${stringify(rowState(store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === sel.kind))} ${store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed) ? "justify-center" : ""}`)}${attr("title", sel.label)}${attr("aria-current", store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === sel.kind ? "page" : void 0)}>`);
      Icon($$renderer2, { name: sel.icon });
      $$renderer2.push(`<!----> `);
      if (!store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed)) {
        $$renderer2.push("<!--[0-->");
        $$renderer2.push(`<span class="truncate">${escape_html(sel.label)}</span>`);
      } else {
        $$renderer2.push("<!--[-1-->");
      }
      $$renderer2.push(`<!--]--></button></li>`);
    }
    $$renderer2.push(`<!--]--> <!--[-->`);
    const each_array_1 = ensure_array_like(spawners);
    for (let $$index_1 = 0, $$length = each_array_1.length; $$index_1 < $$length; $$index_1++) {
      let sp = each_array_1[$$index_1];
      $$renderer2.push(`<li><button type="button"${attr_class(`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-sm transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${stringify(rowState(false))} ${store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed) ? "justify-center" : ""}`)}${attr("title", sp.label)}>`);
      Icon($$renderer2, { name: sp.icon });
      $$renderer2.push(`<!----> `);
      if (!store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed)) {
        $$renderer2.push("<!--[0-->");
        $$renderer2.push(`<span class="truncate">${escape_html(sp.label)}</span>`);
      } else {
        $$renderer2.push("<!--[-1-->");
      }
      $$renderer2.push(`<!--]--></button></li>`);
    }
    $$renderer2.push(`<!--]--></ul> `);
    if (store_get($$store_subs ??= {}, "$sessions", sessions).length > 0) {
      $$renderer2.push("<!--[0-->");
      $$renderer2.push(`<ul class="mt-2 min-h-0 flex-1 space-y-1 overflow-y-auto border-t border-default pt-2"><!--[-->`);
      const each_array_2 = ensure_array_like(store_get($$store_subs ??= {}, "$sessions", sessions));
      for (let $$index_2 = 0, $$length = each_array_2.length; $$index_2 < $$length; $$index_2++) {
        let s = each_array_2[$$index_2];
        const active = store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "session" && store_get($$store_subs ??= {}, "$activeEntity", activeEntity).id === s.id;
        $$renderer2.push(`<li><div${attr_class(`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-sm transition ${stringify(rowState(active))} ${store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed) ? "justify-center" : "pr-1"}`)}><button type="button"${attr_class(`flex min-w-0 items-center gap-2.5 rounded text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed) ? "" : "flex-1"}`)}${attr("title", sessionTitle(s))}${attr("aria-label", sessionTitle(s))}${attr("aria-current", active ? "true" : void 0)}>`);
        if (store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed)) {
          $$renderer2.push("<!--[0-->");
          $$renderer2.push(`<span class="relative inline-flex shrink-0">`);
          Icon($$renderer2, { name: s.kind });
          $$renderer2.push(`<!----> <span class="absolute -right-1 -top-1">`);
          StatusDot($$renderer2, { status: sessionStatusDot[s.status], size: 7 });
          $$renderer2.push(`<!----></span></span>`);
        } else {
          $$renderer2.push("<!--[-1-->");
          StatusDot($$renderer2, { status: sessionStatusDot[s.status] });
          $$renderer2.push(`<!----> `);
          Icon($$renderer2, { name: s.kind, size: 16 });
          $$renderer2.push(`<!----> <span class="min-w-0 flex-1 truncate">${escape_html(sessionLabel(s))}</span>`);
        }
        $$renderer2.push(`<!--]--></button> `);
        if (!store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed)) {
          $$renderer2.push("<!--[0-->");
          $$renderer2.push(`<button type="button" class="shrink-0 rounded p-1 opacity-60 transition hover:opacity-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"${attr("title", `Close ${stringify(sessionLabel(s))}`)}${attr("aria-label", `Close ${stringify(sessionLabel(s))}`)}>`);
          Icon($$renderer2, { name: "close", size: 14 });
          $$renderer2.push(`<!----></button>`);
        } else {
          $$renderer2.push("<!--[-1-->");
        }
        $$renderer2.push(`<!--]--></div></li>`);
      }
      $$renderer2.push(`<!--]--></ul>`);
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--></nav> <footer${attr_class(`border-t border-default px-2 py-3 ${store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed) ? "flex flex-col items-center gap-1" : "flex items-center gap-1"}`)}>`);
    Button($$renderer2, {
      variant: "icon",
      title: "Command palette (⌘K)",
      onclick: () => palette.open(),
      children: ($$renderer3) => {
        Icon($$renderer3, { name: "command" });
      }
    });
    $$renderer2.push(`<!----> `);
    ThemeToggle($$renderer2);
    $$renderer2.push(`<!----> `);
    Button($$renderer2, {
      variant: "icon",
      title: "Support ValkyrieSSH",
      onclick: () => support.open(),
      children: ($$renderer3) => {
        Icon($$renderer3, { name: "telegram" });
      }
    });
    $$renderer2.push(`<!----> <button type="button"${attr_class(`grid h-9 w-9 place-items-center rounded-full transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "settings" ? "bg-accent text-accent-fg" : "text-muted hover:bg-surface-inset hover:text-fg"}`)} title="Settings" aria-label="Settings"${attr("aria-current", store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "settings" ? "page" : void 0)}>`);
    Icon($$renderer2, { name: "settings" });
    $$renderer2.push(`<!----></button></footer></aside>`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function isBreaching(m, thresholds) {
  if (!m) return false;
  const checks = [
    ["cpu", m.cpuPercent],
    ["ram", m.ramPercent],
    ["disk", m.diskPercent],
    ["gpu", m.gpuPercent],
    ["vram", m.vramPercent]
  ];
  return checks.some(([key, value]) => {
    if (value == null) return false;
    const rule = resolveThreshold(thresholds, key);
    return !rule.ignore && value >= rule.warn;
  });
}
function deriveHostSummary(hostList, statusMap, metricMap, thresholdsMap) {
  let online = 0;
  let alert = 0;
  let offline = 0;
  for (const host of hostList) {
    if (statusMap.get(host.name)?.kind === "connected") {
      const sample = host.monitoring === "ssh" ? metricMap.get(host.name) : void 0;
      if (isBreaching(sample, thresholdsMap?.[host.name])) alert++;
      else online++;
    } else {
      offline++;
    }
  }
  return { total: hostList.length, online, alert, offline };
}
const hostSummary = derived(
  [hosts, statuses, metrics, metricThresholds],
  ([$hosts, $statuses, $metrics, $metricThresholds]) => deriveHostSummary($hosts, $statuses, $metrics, $metricThresholds)
);
function StatusBar($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    const streamerLabel = "Streamer mode is on";
    $$renderer2.push(`<footer class="col-span-2 col-start-1 row-start-2 flex items-center justify-between gap-4 border-t border-default bg-surface px-5 py-2 text-xs text-muted">`);
    if (store_get($$store_subs ??= {}, "$lastError", lastError)) {
      $$renderer2.push("<!--[0-->");
      const text = store_get($$store_subs ??= {}, "$maskText", maskText)(store_get($$store_subs ??= {}, "$lastError", lastError));
      $$renderer2.push(`<span class="min-w-0 truncate text-status-crit"${attr("title", text)}>${escape_html(text)}</span>`);
    } else {
      $$renderer2.push("<!--[-1-->");
      $$renderer2.push(`<span class="min-w-0 truncate">Ready</span>`);
    }
    $$renderer2.push(`<!--]--> <div class="flex shrink-0 items-center gap-3">`);
    if (store_get($$store_subs ??= {}, "$streamerMode", streamerMode)) {
      $$renderer2.push("<!--[0-->");
      $$renderer2.push(`<span class="flex text-fg" role="img"${attr("title", `Streamer mode is on (${stringify(streamerChordLabel)})`)}${attr("aria-label", streamerLabel)}>`);
      Icon($$renderer2, { name: "eye", size: 14 });
      $$renderer2.push(`<!----></span>`);
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--> <span>${escape_html(store_get($$store_subs ??= {}, "$hostSummary", hostSummary).total)} ${escape_html(store_get($$store_subs ??= {}, "$hostSummary", hostSummary).total === 1 ? "host" : "hosts")}</span> <span class="flex items-center gap-1.5">`);
    StatusDot($$renderer2, { status: "ok", label: "online" });
    $$renderer2.push(`<!---->${escape_html(store_get($$store_subs ??= {}, "$hostSummary", hostSummary).online)} online</span> <span class="flex items-center gap-1.5">`);
    StatusDot($$renderer2, { status: "warn", label: "alert" });
    $$renderer2.push(`<!---->${escape_html(store_get($$store_subs ??= {}, "$hostSummary", hostSummary).alert)} alert</span> <span class="flex items-center gap-1.5">`);
    StatusDot($$renderer2, { status: "off", label: "offline" });
    $$renderer2.push(`<!---->${escape_html(store_get($$store_subs ??= {}, "$hostSummary", hostSummary).offline)} offline</span></div></footer>`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function CommandPalette($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let query = "";
    let selected = 0;
    const items = derived$1(() => paletteItems(store_get($$store_subs ??= {}, "$palette", palette).mode, store_get($$store_subs ??= {}, "$hosts", hosts), store_get($$store_subs ??= {}, "$sessions", sessions), query));
    const firstSession = derived$1(() => items().findIndex((it) => it.kind === "session"));
    const firstHost = derived$1(() => items().findIndex((it) => it.kind === "host"));
    const firstCommand = derived$1(() => items().findIndex((it) => it.kind === "command"));
    const placeholder = derived$1(() => store_get($$store_subs ??= {}, "$palette", palette).mode === "pickHost" ? "Pick a host…" : "Search hosts, sessions and commands…");
    const emptyMessage = derived$1(() => store_get($$store_subs ??= {}, "$palette", palette).mode === "pickHost" ? "No hosts configured." : "No matches.");
    const rowState = (active) => active ? "bg-accent text-accent-fg" : "text-muted hover:bg-surface-inset hover:text-fg";
    const sectionHead = "px-3 pb-1 pt-2 text-[11px] font-medium uppercase tracking-[0.18em] text-faint";
    if (store_get($$store_subs ??= {}, "$palette", palette).open) {
      $$renderer2.push("<!--[0-->");
      $$renderer2.push(`<div class="fixed inset-0 z-50 flex items-start justify-center px-4 pt-[14vh]" role="dialog" aria-modal="true"${attr("aria-label", store_get($$store_subs ??= {}, "$palette", palette).mode === "pickHost" ? "Pick a host" : "Command palette")}><button type="button" tabindex="-1" aria-label="Dismiss" class="absolute inset-0 bg-overlay"></button> <div class="relative w-full max-w-xl overflow-hidden rounded-2xl border border-default bg-glass shadow-soft backdrop-blur-md"><div class="flex items-center gap-3 border-b border-default px-4"><span class="text-faint">`);
      Icon($$renderer2, { name: "search" });
      $$renderer2.push(`<!----></span> <input${attr("value", query)} type="text"${attr("placeholder", placeholder())}${attr("aria-label", placeholder())} autocomplete="off" spellcheck="false" class="w-full bg-transparent py-3.5 text-sm text-fg outline-none placeholder:text-faint"/></div> <ul class="max-h-[min(24rem,50vh)] overflow-y-auto p-2">`);
      if (items().length === 0) {
        $$renderer2.push("<!--[0-->");
        $$renderer2.push(`<li class="px-3 py-6 text-center text-sm text-muted">${escape_html(emptyMessage())}</li>`);
      } else {
        $$renderer2.push("<!--[-1-->");
        $$renderer2.push(`<!--[-->`);
        const each_array = ensure_array_like(items());
        for (let i = 0, $$length = each_array.length; i < $$length; i++) {
          let item = each_array[i];
          if (store_get($$store_subs ??= {}, "$palette", palette).mode === "navigate" && i === firstSession()) {
            $$renderer2.push("<!--[0-->");
            $$renderer2.push(`<li${attr_class(clsx(sectionHead))}>Sessions</li>`);
          } else {
            $$renderer2.push("<!--[-1-->");
          }
          $$renderer2.push(`<!--]--> `);
          if (store_get($$store_subs ??= {}, "$palette", palette).mode === "navigate" && i === firstHost()) {
            $$renderer2.push("<!--[0-->");
            $$renderer2.push(`<li${attr_class(clsx(sectionHead))}>Hosts</li>`);
          } else {
            $$renderer2.push("<!--[-1-->");
          }
          $$renderer2.push(`<!--]--> `);
          if (i === firstCommand()) {
            $$renderer2.push("<!--[0-->");
            $$renderer2.push(`<li${attr_class(clsx(sectionHead))}>Commands</li>`);
          } else {
            $$renderer2.push("<!--[-1-->");
          }
          $$renderer2.push(`<!--]--> <li><button type="button"${attr("data-index", i)}${attr("aria-current", selected === i ? "true" : void 0)}${attr_class(`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left text-sm transition ${stringify(rowState(selected === i))}`)}>`);
          if (item.kind === "session") {
            $$renderer2.push("<!--[0-->");
            StatusDot($$renderer2, { status: sessionStatusDot[item.session.status] });
            $$renderer2.push(`<!----> `);
            Icon($$renderer2, { name: item.session.kind, size: 16 });
            $$renderer2.push(`<!----> <span class="min-w-0 flex-1 truncate">${escape_html(sessionLabel(item.session))}</span>`);
          } else if (item.kind === "command") {
            $$renderer2.push("<!--[1-->");
            Icon($$renderer2, { name: "eye", size: 16 });
            $$renderer2.push(`<!----> <span class="min-w-0 flex-1 truncate">${escape_html(item.label)}</span> <span${attr_class(`shrink-0 font-mono text-xs ${selected === i ? "" : "text-faint"}`)}>${escape_html(streamerChordLabel)}</span>`);
          } else {
            $$renderer2.push("<!--[-1-->");
            StatusDot($$renderer2, {
              status: hostStatusDot(store_get($$store_subs ??= {}, "$statuses", statuses).get(item.host.name))
            });
            $$renderer2.push(`<!----> <span class="min-w-0 flex-1 truncate font-medium">${escape_html(item.host.name)}</span> <span${attr_class(`shrink-0 truncate font-mono text-xs ${selected === i ? "" : "text-faint"}`)}>${escape_html(item.host.user)}@${escape_html(displayHostname(item.host.hostname, store_get($$store_subs ??= {}, "$streamerMode", streamerMode)))}</span>`);
          }
          $$renderer2.push(`<!--]--></button></li>`);
        }
        $$renderer2.push(`<!--]-->`);
      }
      $$renderer2.push(`<!--]--></ul> <div class="flex items-center gap-4 border-t border-default px-4 py-2 font-mono text-[11px] text-faint"><span>↑↓ navigate</span> <span>↵ select</span> <span>esc close</span></div></div></div>`);
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]-->`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function SupportModal($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    const links = [
      {
        icon: "star",
        title: "Star it on GitHub",
        locator: "github.com/mwbreur/ValkyrieSSH",
        url: "https://github.com/mwbreur/ValkyrieSSH"
      },
      {
        icon: "telegram",
        title: "Follow on Telegram",
        locator: "@timhartmanndev",
        url: "https://t.me/timhartmanndev"
      }
    ];
    Modal($$renderer2, {
      label: "Support ValkyrieSSH",
      onClose: support.close,
      children: ($$renderer3) => {
        $$renderer3.push(`<div class="relative p-6"><button type="button" class="absolute right-4 top-4 rounded-full p-1.5 text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus" title="Close" aria-label="Close">`);
        Icon($$renderer3, { name: "close", size: 16 });
        $$renderer3.push(`<!----></button> <div class="mb-5 flex items-center gap-2.5">`);
        Logo($$renderer3, { size: 20 });
        $$renderer3.push(`<!----> <span class="text-sm font-bold tracking-wide">ValkyrieSSH</span></div> <h2 class="text-xl font-light leading-snug">Free and <span class="font-bold">open source</span>, forever.</h2> <p class="mt-3 text-sm leading-relaxed text-muted">No paid tiers, no ads, no upsells. I build ValkyrieSSH in the open and I do not plan to
      monetize it.</p> <p class="mt-5 text-[11px] font-medium uppercase tracking-[0.18em] text-faint">Two small things help it grow</p> <div class="mt-2.5 space-y-2.5"><!--[-->`);
        const each_array = ensure_array_like(links);
        for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
          let link = each_array[$$index];
          $$renderer3.push(`<button type="button" class="group flex w-full items-center gap-4 rounded-xl border border-default bg-surface px-4 py-3 text-left transition hover:border-strong hover:bg-surface-inset focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"><span class="grid h-10 w-10 shrink-0 place-items-center rounded-full border border-default text-fg transition group-hover:border-strong">`);
          Icon($$renderer3, { name: link.icon });
          $$renderer3.push(`<!----></span> <span class="min-w-0 flex-1"><span class="block text-sm font-medium">${escape_html(link.title)}</span> <span class="block truncate font-mono text-xs text-muted">${escape_html(link.locator)}</span></span> <span class="shrink-0 text-muted transition-transform group-hover:translate-x-0.5" aria-hidden="true">→</span></button>`);
        }
        $$renderer3.push(`<!--]--></div> <p class="mt-4 text-xs leading-relaxed text-faint">Telegram is where I post release notes and the rest of what I build.</p></div>`);
      }
    });
  });
}
function KeySetupProgress($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let reloaded = Promise.resolve();
    async function openTerminal(hostName) {
      await reloaded;
      spawnSession("terminal", hostName);
      dismissKeySetup();
    }
    if (store_get($$store_subs ??= {}, "$keySetup", keySetup)) {
      $$renderer2.push("<!--[0-->");
      const run = store_get($$store_subs ??= {}, "$keySetup", keySetup);
      const phase = run.phase;
      Modal($$renderer2, {
        label: "Key setup",
        onClose: dismissKeySetup,
        children: ($$renderer3) => {
          $$renderer3.push(`<div class="space-y-4 px-5 py-4"><div class="flex items-center gap-2.5">`);
          Icon($$renderer3, { name: "key", size: 16 });
          $$renderer3.push(`<!----> <h2 class="min-w-0 truncate text-sm font-semibold">SSH key setup — ${escape_html(run.hostName)}</h2></div> `);
          if (phase.kind === "running") {
            $$renderer3.push("<!--[0-->");
            const index = phase.step?.index ?? 0;
            const total = phase.step?.total ?? 6;
            $$renderer3.push(`<div class="space-y-2"><div class="flex items-center justify-between gap-3 text-xs"><span class="min-w-0 truncate text-muted">${escape_html(phase.step?.description ?? "Connecting…")}</span> <span class="shrink-0 tabular-nums text-faint">${escape_html(index)}/${escape_html(total)}</span></div> <div class="h-1.5 overflow-hidden rounded-full bg-surface-inset"><div class="h-full rounded-full bg-accent transition-[width] duration-300"${attr_style(`width: ${stringify(total ? Math.round(index / total * 100) : 0)}%`)}></div></div></div> <p class="text-xs text-faint">Generating a key, authorising it on the server, and — with sudo — disabling
          password auth. Password auth is never disabled before key auth is verified.</p>`);
          } else if (phase.kind === "complete") {
            $$renderer3.push("<!--[1-->");
            $$renderer3.push(`<div class="flex items-start gap-2.5"><span class="mt-0.5 shrink-0">`);
            StatusDot($$renderer3, { status: phase.passwordOff ? "ok" : "warn", size: 9 });
            $$renderer3.push(`<!----></span> <div class="min-w-0 space-y-1">`);
            if (phase.passwordOff) {
              $$renderer3.push("<!--[0-->");
              $$renderer3.push(`<p class="text-sm font-medium">Key login is set up and password login is off</p> <p class="break-all font-mono text-xs text-muted">${escape_html(phase.keyPath)}</p> <p class="text-xs text-faint">The server's SSH settings were changed; a backup is kept at <span class="break-all font-mono">/etc/ssh/sshd_config.omnyssh_backup.*</span>.</p> <p class="text-xs text-faint">The password saved in ValkyrieSSH was removed.</p>`);
            } else {
              $$renderer3.push("<!--[-1-->");
              $$renderer3.push(`<p class="text-sm font-medium">Key login works. Password login is still on — ValkyrieSSH needs sudo without a
                password prompt to change server settings.</p> <p class="break-all font-mono text-xs text-muted">${escape_html(phase.keyPath)}</p> <p class="text-xs text-faint">Your saved password was kept.</p>`);
            }
            $$renderer3.push(`<!--]--></div></div> <div class="flex justify-end">`);
            Button($$renderer3, {
              variant: "primary",
              onclick: dismissKeySetup,
              children: ($$renderer4) => {
                $$renderer4.push(`<!---->Done`);
              }
            });
            $$renderer3.push(`<!----></div>`);
          } else if (phase.kind === "failed") {
            $$renderer3.push("<!--[2-->");
            $$renderer3.push(`<div class="flex items-start gap-2.5"><span class="mt-0.5 shrink-0">`);
            StatusDot($$renderer3, { status: "crit", size: 9 });
            $$renderer3.push(`<!----></span> <div class="min-w-0 space-y-1">`);
            if (phase.passwordMayBeOff) {
              $$renderer3.push("<!--[0-->");
              $$renderer3.push(`<p class="text-sm font-medium">Key setup failed — password login may be off</p> <p class="text-xs text-muted">The server's SSH settings may have been changed. Password login may be off
                now, or after the SSH service next restarts. The new key was saved for this
                host.</p> <p class="text-xs text-muted">To see, open a terminal and run <span class="break-all font-mono">sudo sshd -T | grep -i passwordauthentication</span>.</p> <p class="text-xs text-muted">To turn passwords back on, restore <span class="font-mono">/etc/ssh/sshd_config</span> from the newest <span class="break-all font-mono">/etc/ssh/sshd_config.omnyssh_backup.*</span> and reload sshd. If you
                can't log in, use your hosting provider's console.</p>`);
            } else {
              $$renderer3.push("<!--[-1-->");
              $$renderer3.push(`<p class="text-sm font-medium">Key setup failed</p>`);
            }
            $$renderer3.push(`<!--]--> <p class="break-words text-xs text-muted">${escape_html(store_get($$store_subs ??= {}, "$maskText", maskText)(phase.error))}</p> `);
            if (!phase.passwordMayBeOff) {
              $$renderer3.push("<!--[0-->");
              $$renderer3.push(`<p class="text-xs text-faint">Password login was not changed.</p>`);
            } else {
              $$renderer3.push("<!--[-1-->");
            }
            $$renderer3.push(`<!--]--></div></div> <div class="flex justify-end gap-2">`);
            if (phase.passwordMayBeOff) {
              $$renderer3.push("<!--[0-->");
              Button($$renderer3, {
                variant: "secondary",
                onclick: () => openTerminal(run.hostName),
                children: ($$renderer4) => {
                  $$renderer4.push(`<!---->Open terminal`);
                }
              });
            } else {
              $$renderer3.push("<!--[-1-->");
            }
            $$renderer3.push(`<!--]--> `);
            Button($$renderer3, {
              variant: "ghost",
              onclick: dismissKeySetup,
              children: ($$renderer4) => {
                $$renderer4.push(`<!---->Close`);
              }
            });
            $$renderer3.push(`<!----></div>`);
          } else {
            $$renderer3.push("<!--[-1-->");
            $$renderer3.push(`<div class="flex items-start gap-2.5"><span class="mt-0.5 shrink-0">`);
            StatusDot($$renderer3, { status: "warn", size: 9 });
            $$renderer3.push(`<!----></span> <div class="min-w-0 space-y-1"><p class="text-sm font-medium">Password login was turned back on</p> <p class="text-xs text-muted">A step after password login was turned off failed, so ValkyrieSSH restored the
              server's SSH settings from its backup. Password login works as before.</p> <p class="break-words text-xs text-faint">Cause: ${escape_html(store_get($$store_subs ??= {}, "$maskText", maskText)(phase.result))}</p></div></div> <div class="flex justify-end">`);
            Button($$renderer3, {
              variant: "ghost",
              onclick: dismissKeySetup,
              children: ($$renderer4) => {
                $$renderer4.push(`<!---->Close`);
              }
            });
            $$renderer3.push(`<!----></div>`);
          }
          $$renderer3.push(`<!--]--></div>`);
        }
      });
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]-->`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function PassphrasePrompt($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let passphrase = "";
    const keyPath = derived$1(() => store_get($$store_subs ??= {}, "$passphrasePrompt", passphrasePrompt)?.keyPath);
    function cancel() {
      if (keyPath()) settlePassphrase(keyPath());
    }
    const field = "w-full rounded-lg bg-surface-inset px-3 py-2 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-focus placeholder:text-faint";
    if (store_get($$store_subs ??= {}, "$passphrasePrompt", passphrasePrompt)) {
      $$renderer2.push("<!--[0-->");
      const prompt = store_get($$store_subs ??= {}, "$passphrasePrompt", passphrasePrompt);
      Modal($$renderer2, {
        label: "Unlock SSH key",
        onClose: cancel,
        children: ($$renderer3) => {
          $$renderer3.push(`<form class="space-y-4 px-5 py-4"><div class="space-y-1"><div class="flex items-center gap-2.5">`);
          Icon($$renderer3, { name: "key", size: 16 });
          $$renderer3.push(`<!----> <h2 class="min-w-0 truncate text-sm font-semibold">Unlock SSH key — ${escape_html(prompt.hostName)}</h2></div> <p class="break-all font-mono text-xs text-muted">${escape_html(prompt.keyPath)}</p></div> <label class="block space-y-1 text-xs font-medium text-muted"><span>Passphrase</span> <input type="password"${attr("value", passphrase)}${attr_class(clsx(field))} autocomplete="off"/></label> <p class="text-xs text-faint">Kept in memory until you quit ValkyrieSSH, never written to disk. A terminal or file
        session that stopped on this key has to be opened again.</p> `);
          {
            $$renderer3.push("<!--[-1-->");
          }
          $$renderer3.push(`<!--]--> <div class="flex justify-end gap-2">`);
          Button($$renderer3, {
            variant: "ghost",
            type: "button",
            onclick: cancel,
            children: ($$renderer4) => {
              $$renderer4.push(`<!---->Cancel`);
            }
          });
          $$renderer3.push(`<!----> `);
          Button($$renderer3, {
            variant: "primary",
            type: "submit",
            disabled: !passphrase,
            children: ($$renderer4) => {
              $$renderer4.push(`<!---->${escape_html("Unlock")}`);
            }
          });
          $$renderer3.push(`<!----></div></form>`);
        }
      });
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]-->`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function PasswordPrompt($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let password = "";
    const requestId = derived$1(() => store_get($$store_subs ??= {}, "$passwordPrompt", passwordPrompt)?.requestId);
    async function answer(secret) {
      const id = requestId();
      if (id === void 0) return;
      password = "";
      settlePassword(id);
      await answerPassword(id, secret).catch(() => lastError.set("That login stopped waiting for a password. Open it again."));
    }
    const field = "w-full rounded-lg bg-surface-inset px-3 py-2 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-focus placeholder:text-faint";
    if (store_get($$store_subs ??= {}, "$passwordPrompt", passwordPrompt)) {
      $$renderer2.push("<!--[0-->");
      const prompt = store_get($$store_subs ??= {}, "$passwordPrompt", passwordPrompt);
      Modal($$renderer2, {
        label: "SSH login",
        onClose: () => void answer(null),
        backdropCloses: false,
        children: ($$renderer3) => {
          $$renderer3.push(`<form class="space-y-4 px-5 py-4"><div class="space-y-1"><div class="flex items-center gap-2.5">`);
          Icon($$renderer3, { name: "key", size: 16 });
          $$renderer3.push(`<!----> <h2 class="min-w-0 truncate text-sm font-semibold">SSH login — ${escape_html(prompt.hostName)}</h2></div> <p class="break-all font-mono text-xs text-muted">${escape_html(displayLogin(prompt.login, store_get($$store_subs ??= {}, "$streamerMode", streamerMode)))}</p></div> <label class="block space-y-1 text-xs font-medium text-muted"><span>Password</span> <input type="password"${attr("value", password)}${attr_class(clsx(field))} autocomplete="off"/></label> <p class="text-xs text-faint">Kept in memory until you quit ValkyrieSSH, never written to disk.</p> `);
          if (prompt.retry) {
            $$renderer3.push("<!--[0-->");
            $$renderer3.push(`<p class="text-xs text-status-crit">Permission denied, please try again.</p>`);
          } else if (prompt.newHostKey) {
            $$renderer3.push("<!--[1-->");
            $$renderer3.push(`<p class="break-all text-xs text-status-warn">First connection to this server. Its host key was recorded: ${escape_html(prompt.newHostKey)}</p>`);
          } else {
            $$renderer3.push("<!--[-1-->");
          }
          $$renderer3.push(`<!--]--> <div class="flex justify-end gap-2">`);
          Button($$renderer3, {
            variant: "ghost",
            type: "button",
            onclick: () => void answer(null),
            children: ($$renderer4) => {
              $$renderer4.push(`<!---->Cancel`);
            }
          });
          $$renderer3.push(`<!----> `);
          Button($$renderer3, {
            variant: "primary",
            type: "submit",
            disabled: !password,
            children: ($$renderer4) => {
              $$renderer4.push(`<!---->Log in`);
            }
          });
          $$renderer3.push(`<!----></div></form>`);
        }
      });
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]-->`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function UpdateBanner($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let busy = false;
    if (store_get($$store_subs ??= {}, "$availableUpdate", availableUpdate)) {
      $$renderer2.push("<!--[0-->");
      const info = store_get($$store_subs ??= {}, "$availableUpdate", availableUpdate);
      $$renderer2.push(`<div class="pointer-events-none fixed inset-x-0 bottom-14 z-40 flex justify-center px-4"><div class="pointer-events-auto flex w-full max-w-xl items-center gap-3 rounded-2xl border border-default bg-surface-raised px-4 py-3 shadow-soft" role="status"><span class="shrink-0 text-muted">`);
      Icon($$renderer2, { name: "download", size: 18 });
      $$renderer2.push(`<!----></span> <div class="min-w-0"><p class="text-sm font-medium">Update available — v${escape_html(info.version)}</p> <p class="truncate text-xs text-muted">A newer ValkyrieSSH release is ready.</p></div> <div class="ml-auto flex shrink-0 items-center gap-1.5"><button type="button" class="rounded-full px-3 py-1.5 text-sm transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus bg-accent text-accent-fg hover:opacity-90"${attr("disabled", busy, true)}>Download</button> <button type="button" class="rounded-full px-3 py-1.5 text-sm transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus text-muted hover:bg-surface-inset hover:text-fg"${attr("disabled", busy, true)}>Skip</button> <button type="button" class="grid h-8 w-8 place-items-center rounded-full text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus" title="Dismiss" aria-label="Dismiss update notice">`);
      Icon($$renderer2, { name: "close", size: 15 });
      $$renderer2.push(`<!----></button></div></div></div>`);
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]-->`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function AppShell($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let { children } = $$props;
    $$renderer2.push(`<div${attr_class(`relative grid h-screen grid-rows-[1fr_auto] overflow-hidden bg-bg text-fg transition-[grid-template-columns] duration-200 ease-out ${store_get($$store_subs ??= {}, "$sidebarCollapsed", sidebarCollapsed) ? "grid-cols-[var(--rail-w)_1fr]" : "grid-cols-[15rem_1fr]"}`)}><div data-tauri-drag-region="" class="absolute inset-x-0 top-0 z-20 h-[var(--titlebar-h)]"></div> `);
    Sidebar($$renderer2);
    $$renderer2.push(`<!----> <main class="col-start-2 row-start-1 min-h-0 overflow-hidden">`);
    children($$renderer2);
    $$renderer2.push(`<!----></main> `);
    StatusBar($$renderer2);
    $$renderer2.push(`<!----> `);
    CommandPalette($$renderer2);
    $$renderer2.push(`<!----> `);
    if (store_get($$store_subs ??= {}, "$support", support)) {
      $$renderer2.push("<!--[0-->");
      SupportModal($$renderer2);
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--> `);
    KeySetupProgress($$renderer2);
    $$renderer2.push(`<!----> `);
    PassphrasePrompt($$renderer2);
    $$renderer2.push(`<!----> `);
    PasswordPrompt($$renderer2);
    $$renderer2.push(`<!----> `);
    UpdateBanner($$renderer2);
    $$renderer2.push(`<!----></div>`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
const bracketed = (address) => address.includes(":") ? `[${address}]` : address;
function deriveTunnel(host, status) {
  if (host.localForwards.length === 0) return void 0;
  const base = { forwards: host.localForwards, autostart: host.tunnelAutostart };
  switch (status?.kind) {
    case "connecting":
      return { ...base, running: true, dot: "unknown", label: "Connecting…" };
    case "up":
      return { ...base, running: true, dot: "ok", label: "Active" };
    case "retrying":
      return { ...base, running: true, dot: "warn", label: "Reconnecting…", message: status.message };
    case "failed":
      return { ...base, running: false, dot: "off", label: "Failed", message: status.message };
    default:
      return { ...base, running: false, dot: "unknown", label: "Off" };
  }
}
function shown(address, streamerOn) {
  return REVEALS_NOTHING.test(address) ? address : displayHostname(address, streamerOn);
}
function forwardListen(f, streamerOn) {
  const bind = f.bindAddress == null ? "localhost" : f.bindAddress === "" ? "*" : f.bindAddress;
  return `${bracketed(shown(bind, streamerOn))}:${f.bindPort}`;
}
function forwardTarget(f, streamerOn) {
  return `${bracketed(shown(f.remoteHost, streamerOn))}:${f.remotePort}`;
}
const SEVERITY = ["ok", "warn", "crit"];
const SERVICE_NAMES = {
  docker: "Docker",
  nginx: "Nginx",
  postgresql: "PostgreSQL",
  redis: "Redis",
  nodejs: "Node.js"
};
function metricRow(label, value, key, thresholds) {
  const percent = value ?? null;
  const rule = resolveThreshold(thresholds, key);
  return {
    label,
    percent,
    status: percent == null ? "unknown" : evaluateMetricStatus(percent, rule),
    ignored: rule.ignore || void 0
  };
}
function worstSeverity(rows) {
  let worst = "ok";
  for (const row of rows) {
    if (row.percent == null || row.ignored) continue;
    if (SEVERITY.indexOf(row.status) > SEVERITY.indexOf(worst)) worst = row.status;
  }
  return worst;
}
function metricValue(service, name) {
  return service.metrics.find((m) => m.name === name)?.value;
}
function serviceDetail(service) {
  if (service.kind !== "docker") return "";
  const total = metricValue(service, "containers_total");
  if (total == null) return "";
  if (total === 0) return "no containers";
  const running = metricValue(service, "containers_running") ?? 0;
  return `${running}/${total} running`;
}
function deriveCard(host, status, m, svc, tunnel, thresholds) {
  if (host.monitoring !== "ssh") {
    const kind2 = status?.kind;
    return {
      host,
      overall: kind2 === "connected" ? "ok" : kind2 === "failed" ? "off" : "unknown",
      offline: kind2 === "failed",
      reachability: kind2 === "connected" ? "reachable" : kind2 === "failed" ? "unreachable" : "checking",
      failure: failureOf(status),
      metricRows: [],
      topProcesses: [],
      detectedServices: [],
      tunnel: deriveTunnel(host, tunnel)
    };
  }
  const metricRows = [
    metricRow("CPU", m?.cpuPercent, "cpu", thresholds),
    metricRow("RAM", m?.ramPercent, "ram", thresholds),
    metricRow("Disk", m?.diskPercent, "disk", thresholds)
  ];
  if (m?.gpuPercent != null) metricRows.push(metricRow("GPU", m.gpuPercent, "gpu", thresholds));
  if (m?.vramPercent != null) metricRows.push(metricRow("VRAM", m.vramPercent, "vram", thresholds));
  const kind = status?.kind;
  const connected = kind === "connected";
  const overall = connected ? worstSeverity(metricRows) : kind === "failed" ? "off" : "unknown";
  const offline = (kind === void 0 || kind === "unknown" || kind === "failed") && m === void 0;
  const detectedServices = svc?.kind === "detected" ? svc.services.map((s) => ({ kind: s.kind, name: SERVICE_NAMES[s.kind], detail: serviceDetail(s) })) : [];
  return {
    host,
    overall,
    offline,
    failure: failureOf(status),
    metricRows,
    uptime: m?.uptime ?? void 0,
    osInfo: m?.osInfo ?? void 0,
    topProcesses: m?.topProcesses ?? [],
    detectedServices,
    servicesError: svc?.kind === "failed" ? svc.message : void 0,
    tunnel: deriveTunnel(host, tunnel)
  };
}
function failureOf(status) {
  return status?.kind === "failed" ? status.message : void 0;
}
const serverCards = derived(
  [hosts, statuses, metrics, services, tunnels, metricThresholds],
  ([$hosts, $statuses, $metrics, $services, $tunnels, $metricThresholds]) => $hosts.map(
    (host) => deriveCard(
      host,
      $statuses.get(host.name),
      $metrics.get(host.name),
      $services.get(host.name),
      $tunnels.get(host.name),
      $metricThresholds[host.name]
    )
  )
);
function filterHosts(cards, query) {
  const q = query.trim().toLowerCase();
  if (!q) return cards;
  return cards.filter(
    ({ host }) => host.name.toLowerCase().includes(q) || host.hostname.toLowerCase().includes(q) || host.tags.some((t) => t.toLowerCase().includes(q)) || (host.notes?.toLowerCase().includes(q) ?? false)
  );
}
function statusRank(card) {
  if (card.overall === "off") return 2;
  return card.overall === "unknown" ? 1 : 0;
}
const nameKey = (h) => JSON.stringify([h.name]);
const addressKey = (h) => JSON.stringify([h.name, h.user, h.hostname, h.port]);
function orderKeys(hosts2) {
  const seen = /* @__PURE__ */ new Set();
  const repeated = /* @__PURE__ */ new Set();
  for (const { name } of hosts2) (seen.has(name) ? repeated : seen).add(name);
  const keyOf = (h) => repeated.has(h.name) ? addressKey(h) : nameKey(h);
  const copies = /* @__PURE__ */ new Map();
  const later = /* @__PURE__ */ new Map();
  for (const h of hosts2) {
    const key = keyOf(h);
    const n = copies.get(key) ?? 0;
    copies.set(key, n + 1);
    if (n) later.set(h, JSON.stringify([h.name, h.user, h.hostname, h.port, n]));
  }
  return (h) => later.get(h) ?? keyOf(h);
}
const byHostName = new Intl.Collator("en", { numeric: true, sensitivity: "base" });
function sortCards(cards, sort, order, keyOf) {
  const sorted = [...cards];
  if (sort === "name") return sorted.sort((a, b) => byHostName.compare(a.host.name, b.host.name));
  if (sort === "status") return sorted.sort((a, b) => statusRank(a) - statusRank(b));
  const rank = new Map(order.map((key, i) => [key, i]));
  const at = ({ host: h }) => rank.get(keyOf(h)) ?? rank.get(addressKey(h)) ?? rank.get(nameKey(h)) ?? order.length;
  return sorted.sort((a, b) => at(a) - at(b));
}
const byTagName = (a, b) => {
  const la = a.toLowerCase();
  const lb = b.toLowerCase();
  if (la !== lb) return la < lb ? -1 : 1;
  return a < b ? -1 : a > b ? 1 : 0;
};
function groupByTag(cards) {
  const sections = /* @__PURE__ */ new Map();
  for (const card of cards) {
    const tag = card.host.tags.map((t) => t.trim()).find((t) => t !== "") ?? null;
    const section = sections.get(tag);
    if (section) section.push(card);
    else sections.set(tag, [card]);
  }
  return [...sections].map(([tag, cards2]) => ({ tag, cards: cards2 })).sort((a, b) => a.tag === null ? 1 : b.tag === null ? -1 : byTagName(a.tag, b.tag));
}
const QUICK_ACTIONS = [
  { id: "sh", label: "sh", kind: "terminal" },
  { id: "files", label: "files", kind: "sftp" }
];
function Select($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    let {
      value = void 0,
      class: className = "",
      children,
      $$slots,
      $$events,
      ...rest
    } = $$props;
    $$renderer2.push(`<span class="relative block">`);
    $$renderer2.select(
      {
        value,
        ...rest,
        class: `${stringify(className)} appearance-none pr-9`
      },
      ($$renderer3) => {
        children($$renderer3);
        $$renderer3.push(`<!---->`);
      },
      void 0,
      void 0,
      void 0,
      void 0,
      true
    );
    $$renderer2.push(` <svg class="pointer-events-none absolute right-3 top-1/2 h-3 w-3 -translate-y-1/2 text-faint" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4.5 6 7.5 9 4.5"></path></svg></span>`);
    bind_props($$props, { value });
  });
}
function Sparkline($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    let { samples = [], value = null, tone = "cyan", uid = "sp" } = $$props;
    const W = 120;
    const H = 36;
    const PAD_Y = 3;
    const colorVar = derived$1(() => tone === "crit" ? "var(--status-crit)" : tone === "warn" ? "var(--status-warn)" : tone === "muted" ? "var(--text-faint)" : tone === "violet" ? "var(--chart-violet)" : tone === "emerald" ? "var(--chart-emerald)" : "var(--chart-cyan)");
    const points = derived$1(() => {
      const raw = samples.length >= 2 ? samples : value != null ? [value, value] : [0, 0];
      const n = raw.length;
      return raw.map((v, i) => {
        const clamped = Math.max(0, Math.min(100, v));
        const x = n === 1 ? W : i / (n - 1) * W;
        const y = H - PAD_Y - clamped / 100 * (H - PAD_Y * 2);
        return [Number(x.toFixed(1)), Number(y.toFixed(1))];
      });
    });
    const linePath = derived$1(() => points().map(([x, y], i) => `${i === 0 ? "M" : "L"}${x},${y}`).join(" "));
    const areaPath = derived$1(() => `${linePath()} L${W},${H} L0,${H} Z`);
    const gradId = derived$1(() => `spark-${uid.replace(/[^a-zA-Z0-9_-]/g, "")}`);
    $$renderer2.push(`<svg viewBox="0 0 120 36" preserveAspectRatio="none" class="block h-9 w-full overflow-visible" aria-hidden="true"><defs><linearGradient${attr("id", gradId())} x1="0" y1="0" x2="0" y2="1"><stop offset="0%"${attr("stop-color", colorVar())} stop-opacity="0.48"></stop><stop offset="85%"${attr("stop-color", colorVar())} stop-opacity="0.06"></stop><stop offset="100%"${attr("stop-color", colorVar())} stop-opacity="0"></stop></linearGradient></defs>`);
    if (value != null || samples.length > 0) {
      $$renderer2.push("<!--[0-->");
      $$renderer2.push(`<path${attr("d", areaPath())}${attr("fill", `url(#${gradId()})`)}></path><path${attr("d", linePath())} fill="none"${attr("stroke", colorVar())} stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"></path>`);
    } else {
      $$renderer2.push("<!--[-1-->");
      $$renderer2.push(`<line x1="0"${attr("y1", H - PAD_Y)}${attr("x2", W)}${attr("y2", H - PAD_Y)} stroke="var(--border)" stroke-width="1" stroke-dasharray="3 3"></line>`);
    }
    $$renderer2.push(`<!--]--></svg>`);
  });
}
function Dashboard($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    function sparkTone(label, status, ignored) {
      if (ignored) return "muted";
      if (status === "crit") return "crit";
      if (status === "warn") return "warn";
      if (label === "RAM" || label === "GPU" || label === "VRAM") return "violet";
      return "cyan";
    }
    ({
      cpu: { ...DEFAULT_THRESHOLD },
      ram: { ...DEFAULT_THRESHOLD },
      disk: { ...DEFAULT_THRESHOLD },
      gpu: { ...DEFAULT_THRESHOLD },
      vram: { ...DEFAULT_THRESHOLD }
    });
    let query = "";
    let searchOpen = false;
    const searching = derived$1(() => query.trim() !== "");
    const keyOf = derived$1(() => orderKeys(store_get($$store_subs ??= {}, "$hosts", hosts)));
    const visibleCards = derived$1(() => onScreen(filterHosts(store_get($$store_subs ??= {}, "$serverCards", serverCards), query)));
    const groups = derived$1(() => store_get($$store_subs ??= {}, "$dashboardView", dashboardView).groupByTag ? groupByTag(visibleCards()) : []);
    function onScreen(cards) {
      return sortCards(cards, store_get($$store_subs ??= {}, "$dashboardView", dashboardView).sort, store_get($$store_subs ??= {}, "$dashboardView", dashboardView).order, keyOf());
    }
    let viewOpen = false;
    const viewChanged = derived$1(() => store_get($$store_subs ??= {}, "$dashboardView", dashboardView).groupByTag || store_get($$store_subs ??= {}, "$dashboardView", dashboardView).sort !== "custom");
    let announcement = "";
    function endDrag() {
      return;
    }
    onDestroy(endDrag);
    let refreshing = false;
    const actionBtn = "inline-flex items-center gap-1.5 rounded-lg border border-default bg-surface-inset/80 px-3 py-1.5 text-xs font-medium text-fg transition hover:border-accent/60 hover:bg-accent/15 hover:text-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";
    const pill = "inline-flex items-center gap-1.5 rounded-full border border-default px-2.5 py-1 text-xs font-medium text-muted transition hover:border-strong hover:bg-accent hover:text-accent-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";
    const roundBtn = "grid h-8 w-8 shrink-0 place-items-center rounded-full border border-default text-muted transition hover:border-strong hover:bg-accent hover:text-accent-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";
    function serverCard($$renderer3, card, run, i, grid) {
      $$renderer3.push(`<div data-card=""${attr_class(`group/card relative ${""}`)}${attr_style("", {
        transform: void 0
      })}>`);
      Surface($$renderer3, {
        class: `flex h-full flex-col gap-4 px-5 py-4 transition-colors hover:border-strong ${""}`,
        children: ($$renderer4) => {
          $$renderer4.push(`<div class="flex min-w-0 items-center justify-between gap-2"><div class="flex min-w-0 items-center gap-2"${attr("title", `${stringify(card.host.user)}@${stringify(displayHostname(card.host.hostname, store_get($$store_subs ??= {}, "$streamerMode", streamerMode)))}:${stringify(card.host.port)}`)}><span class="shrink-0">`);
          StatusDot($$renderer4, {
            status: card.overall,
            size: 9,
            label: `${stringify(card.host.name)} status`
          });
          $$renderer4.push(`<!----></span> <span class="truncate text-[15px] font-semibold tracking-tight text-fg"${attr("title", card.host.name)}>${escape_html(card.host.name)}</span> <span class="shrink-0 text-faint">·</span> <span class="truncate font-mono text-xs text-faint">${escape_html(displayHostname(card.host.hostname, store_get($$store_subs ??= {}, "$streamerMode", streamerMode)))}</span> `);
          if (card.host.passwordAuthDisabled === true) {
            $$renderer4.push("<!--[0-->");
            $$renderer4.push(`<span class="inline-flex shrink-0 items-center rounded-full border border-default p-1 text-faint" role="img" title="Key login only" aria-label="Key login only">`);
            Icon($$renderer4, { name: "shield", size: 10 });
            $$renderer4.push(`<!----></span>`);
          } else if (card.host.passwordAuthDisabled === false) {
            $$renderer4.push("<!--[1-->");
            $$renderer4.push(`<button type="button" class="inline-flex shrink-0 items-center gap-1 rounded-full border border-status-warn px-1.5 py-0.5 text-[10px] text-status-warn hover:bg-surface-inset" title="Key login works, but the server still accepts passwords. Turn off password login…">Password on</button>`);
          } else {
            $$renderer4.push("<!--[-1-->");
          }
          $$renderer4.push(`<!--]--></div> <div class="flex shrink-0 items-center gap-0.5">`);
          if (card.uptime) {
            $$renderer4.push("<!--[0-->");
            $$renderer4.push(`<span class="mr-1.5 text-xs tabular-nums text-muted">up ${escape_html(card.uptime)}</span>`);
          } else {
            $$renderer4.push("<!--[-1-->");
          }
          $$renderer4.push(`<!--]--> `);
          if (card.host.source === "manual" && !card.host.hasKey) {
            $$renderer4.push("<!--[0-->");
            $$renderer4.push(`<button type="button" class="grid h-7 w-7 place-items-center rounded-lg text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus opacity-0 transition-opacity focus-visible:opacity-100 group-hover/card:opacity-100"${attr("title", `Set up an SSH key for ${stringify(card.host.name)}`)}${attr("aria-label", `Set up an SSH key for ${stringify(card.host.name)}`)}>`);
            Icon($$renderer4, { name: "key", size: 13 });
            $$renderer4.push(`<!----></button>`);
          } else {
            $$renderer4.push("<!--[-1-->");
          }
          $$renderer4.push(`<!--]--> `);
          if (card.host.monitoring === "ssh") {
            $$renderer4.push("<!--[0-->");
            $$renderer4.push(`<button type="button"${attr_class(`grid h-7 w-7 place-items-center rounded-lg text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${store_get($$store_subs ??= {}, "$metricThresholds", metricThresholds)[card.host.name] ? "text-accent opacity-100" : "opacity-0 transition-opacity focus-visible:opacity-100 group-hover/card:opacity-100"}`)}${attr("title", `Alert thresholds for ${stringify(card.host.name)}`)}${attr("aria-label", `Alert thresholds for ${stringify(card.host.name)}`)}>`);
            Icon($$renderer4, { name: "settings", size: 13 });
            $$renderer4.push(`<!----></button>`);
          } else {
            $$renderer4.push("<!--[-1-->");
          }
          $$renderer4.push(`<!--]--> <button type="button" class="grid h-7 w-7 place-items-center rounded-lg text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus opacity-0 transition-opacity focus-visible:opacity-100 group-hover/card:opacity-100"${attr("title", `Edit ${stringify(card.host.name)}`)}${attr("aria-label", `Edit ${stringify(card.host.name)}`)}>`);
          Icon($$renderer4, { name: "edit", size: 13 });
          $$renderer4.push(`<!----></button> `);
          if (card.host.source === "manual") {
            $$renderer4.push("<!--[0-->");
            $$renderer4.push(`<button type="button" class="grid h-7 w-7 place-items-center rounded-lg text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus opacity-0 transition-opacity focus-visible:opacity-100 group-hover/card:opacity-100"${attr("title", `Delete ${stringify(card.host.name)}`)}${attr("aria-label", `Delete ${stringify(card.host.name)}`)}>`);
            Icon($$renderer4, { name: "trash", size: 13 });
            $$renderer4.push(`<!----></button>`);
          } else {
            $$renderer4.push("<!--[-1-->");
          }
          $$renderer4.push(`<!--]--> <button type="button" data-grip=""${attr_class(`grid h-7 w-7 place-items-center rounded-lg text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus -mr-1.5 touch-none focus-visible:opacity-100 group-hover/card:opacity-100 ${"cursor-grab opacity-0"}`)} title="Drag to reorder"${attr("aria-label", `Move ${stringify(card.host.name)}`)} aria-describedby="dashboard-reorder-help">`);
          Icon($$renderer4, { name: "grip", size: 13 });
          $$renderer4.push(`<!----></button></div></div> `);
          if (card.reachability) {
            $$renderer4.push("<!--[0-->");
            $$renderer4.push(`<div class="rounded-lg bg-surface-inset px-3 py-3 text-center text-xs"${attr_style(`color: ${stringify(statusToken(card.overall))};`)}>${escape_html(card.reachability)}${escape_html(card.host.monitorPort ? ` · port ${card.host.monitorPort}` : "")}</div>`);
          } else if (card.offline) {
            $$renderer4.push("<!--[1-->");
            $$renderer4.push(`<div class="rounded-lg bg-surface-inset px-3 py-3 text-center text-xs text-faint">offline</div>`);
          } else {
            $$renderer4.push("<!--[-1-->");
            $$renderer4.push(`<div class="grid grid-cols-3 gap-x-5 gap-y-3"><!--[-->`);
            const each_array = ensure_array_like(card.metricRows);
            for (let $$index_4 = 0, $$length = each_array.length; $$index_4 < $$length; $$index_4++) {
              let row = each_array[$$index_4];
              const hist = store_get($$store_subs ??= {}, "$metricHistory", metricHistory).get(card.host.name)?.[row.label] ?? [];
              $$renderer4.push(`<div class="flex flex-col gap-1.5"><div class="flex items-baseline justify-between gap-1"><span class="text-[11px] font-medium uppercase tracking-wider text-muted">${escape_html(row.label)}</span> <span${attr_class(`text-xs font-semibold tabular-nums ${row.percent == null ? "text-faint" : "text-fg"}`)}>${escape_html(row.percent != null ? `${Math.round(row.percent)}%` : "—")}</span></div> `);
              Sparkline($$renderer4, {
                samples: hist,
                value: row.percent,
                tone: sparkTone(row.label, row.status, row.ignored),
                uid: `${card.host.name}-${row.label}`
              });
              $$renderer4.push(`<!----></div>`);
            }
            $$renderer4.push(`<!--]--></div> `);
            if (card.topProcesses.length) {
              $$renderer4.push("<!--[0-->");
              $$renderer4.push(`<ul class="flex flex-wrap gap-x-4 gap-y-1 text-[11px] text-faint"><!--[-->`);
              const each_array_1 = ensure_array_like(card.topProcesses);
              for (let p = 0, $$length = each_array_1.length; p < $$length; p++) {
                let proc = each_array_1[p];
                $$renderer4.push(`<li class="inline-flex items-center gap-1.5 font-mono"><span class="text-muted">${escape_html(proc.name)}</span> <span class="tabular-nums">${escape_html(Math.round(proc.cpuPercent))}%</span></li>`);
              }
              $$renderer4.push(`<!--]--></ul>`);
            } else {
              $$renderer4.push("<!--[-1-->");
            }
            $$renderer4.push(`<!--]-->`);
          }
          $$renderer4.push(`<!--]--> `);
          if (card.failure) {
            $$renderer4.push("<!--[0-->");
            $$renderer4.push(`<p class="select-text break-words text-xs text-status-crit">${escape_html(store_get($$store_subs ??= {}, "$streamerMode", streamerMode) ? "Details hidden in streamer mode" : card.failure)}</p>`);
          } else {
            $$renderer4.push("<!--[-1-->");
          }
          $$renderer4.push(`<!--]--> `);
          if (card.tunnel) {
            $$renderer4.push("<!--[0-->");
            const tunnel = card.tunnel;
            $$renderer4.push(`<div class="space-y-1.5 border-t border-default/60 pt-2.5"><div class="flex items-center gap-2"><span class="text-faint">`);
            Icon($$renderer4, { name: "tunnel", size: 13 });
            $$renderer4.push(`<!----></span> `);
            StatusDot($$renderer4, {
              status: tunnel.dot,
              size: 7,
              label: `${stringify(card.host.name)} tunnel ${stringify(tunnel.label)}`
            });
            $$renderer4.push(`<!----> <span class="text-xs text-muted">${escape_html(tunnel.label)}</span> `);
            if (tunnel.autostart) {
              $$renderer4.push("<!--[0-->");
              $$renderer4.push(`<span class="shrink-0 rounded-full border border-default px-1.5 py-0.5 text-[10px] text-faint" title="Starts when ValkyrieSSH opens">auto</span>`);
            } else {
              $$renderer4.push("<!--[-1-->");
            }
            $$renderer4.push(`<!--]--> <button type="button" class="inline-flex items-center gap-1.5 rounded-full border border-default px-2.5 py-1 text-xs font-medium text-muted transition hover:border-strong hover:bg-accent hover:text-accent-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ml-auto"${attr("title", `${tunnel.running ? "Stop" : "Start"} the tunnel to ${stringify(card.host.name)}`)}${attr("aria-label", `${tunnel.running ? "Stop" : "Start"} the tunnel to ${stringify(card.host.name)}`)}>`);
            Icon($$renderer4, { name: tunnel.running ? "close" : "play", size: 12 });
            $$renderer4.push(`<!----> ${escape_html(tunnel.running ? "Stop" : "Start")}</button></div> <ul class="space-y-0.5"><!--[-->`);
            const each_array_2 = ensure_array_like(tunnel.forwards);
            for (let f = 0, $$length = each_array_2.length; f < $$length; f++) {
              let forward = each_array_2[f];
              $$renderer4.push(`<li class="flex min-w-0 items-center gap-1.5 font-mono text-[11px] text-muted"><span class="truncate">${escape_html(forwardListen(forward, store_get($$store_subs ??= {}, "$streamerMode", streamerMode)))}</span> <span class="shrink-0 text-faint">→</span> <span class="truncate">${escape_html(forwardTarget(forward, store_get($$store_subs ??= {}, "$streamerMode", streamerMode)))}</span></li>`);
            }
            $$renderer4.push(`<!--]--></ul> `);
            if (tunnel.message) {
              $$renderer4.push("<!--[0-->");
              $$renderer4.push(`<p${attr_class(`break-words text-xs ${tunnel.running ? "text-faint" : "text-status-crit"}`)}>${escape_html(store_get($$store_subs ??= {}, "$streamerMode", streamerMode) ? "Details hidden in streamer mode" : tunnel.message)}</p>`);
            } else {
              $$renderer4.push("<!--[-1-->");
            }
            $$renderer4.push(`<!--]--></div>`);
          } else {
            $$renderer4.push("<!--[-1-->");
          }
          $$renderer4.push(`<!--]--> <div class="mt-auto flex flex-wrap items-center justify-between gap-2 pt-1"><div class="flex min-w-0 flex-wrap items-center gap-1.5">`);
          if (card.osInfo) {
            $$renderer4.push("<!--[0-->");
            $$renderer4.push(`<span class="truncate text-[11px] text-faint">${escape_html(card.osInfo)}</span>`);
          } else {
            $$renderer4.push("<!--[-1-->");
          }
          $$renderer4.push(`<!--]--> <!--[-->`);
          const each_array_3 = ensure_array_like(card.detectedServices);
          for (let $$index_7 = 0, $$length = each_array_3.length; $$index_7 < $$length; $$index_7++) {
            let service = each_array_3[$$index_7];
            Chip($$renderer4, {
              children: ($$renderer5) => {
                $$renderer5.push(`<!---->${escape_html(service.detail ? `${service.name} · ${service.detail}` : service.name)}`);
              }
            });
          }
          $$renderer4.push(`<!--]--></div> <div class="ml-auto flex shrink-0 items-center gap-2"><!--[-->`);
          const each_array_4 = ensure_array_like(QUICK_ACTIONS);
          for (let $$index_8 = 0, $$length = each_array_4.length; $$index_8 < $$length; $$index_8++) {
            let action = each_array_4[$$index_8];
            $$renderer4.push(`<button type="button"${attr_class(clsx(actionBtn))}${attr("title", `${action.kind === "terminal" ? "Terminal" : "SFTP"} on ${stringify(card.host.name)}`)}>`);
            Icon($$renderer4, { name: action.kind, size: 13 });
            $$renderer4.push(`<!----> ${escape_html(action.kind === "terminal" ? "Terminal" : "SFTP")}</button>`);
          }
          $$renderer4.push(`<!--]--></div></div>`);
        }
      });
      $$renderer3.push(`<!----></div>`);
    }
    $$renderer2.push(`<section class="min-h-full px-6 pb-8 pt-3"><div class="mb-5 flex items-center gap-3"><h1 class="text-lg font-semibold tracking-tight">Dashboard</h1> <div class="ml-auto flex items-center gap-2"><div class="flex items-center"><input${attr("value", query)} type="text" placeholder="Search hosts…" aria-label="Search hosts"${attr("disabled", !searchOpen, true)}${attr_class(`min-w-0 rounded-full bg-surface-inset py-1.5 text-sm text-fg outline-none transition-all duration-200 placeholder:text-faint focus-visible:ring-2 focus-visible:ring-focus ${"pointer-events-none w-0 px-0 opacity-0"}`)}/> <button type="button"${attr_class(clsx(roundBtn))}${attr("title", "Search hosts")}${attr("aria-label", "Search hosts")}${attr("aria-expanded", searchOpen)}>`);
    Icon($$renderer2, { name: "search", size: 15 });
    $$renderer2.push(`<!----></button></div> <div class="relative"><button type="button" class="grid h-8 w-8 shrink-0 place-items-center rounded-full border border-default text-muted transition hover:border-strong hover:bg-accent hover:text-accent-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus relative" title="View options" aria-label="View options" aria-haspopup="dialog"${attr("aria-expanded", viewOpen)}>`);
    Icon($$renderer2, { name: "layers", size: 15 });
    $$renderer2.push(`<!----> `);
    if (viewChanged()) {
      $$renderer2.push("<!--[0-->");
      $$renderer2.push(`<span class="absolute right-0 top-0 h-2 w-2 rounded-full bg-accent ring-2 ring-bg"></span>`);
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--></button> `);
    {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--></div> <button type="button" class="grid h-8 w-8 shrink-0 place-items-center rounded-full border border-default text-muted transition hover:border-strong hover:bg-accent hover:text-accent-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus disabled:opacity-60" title="Refresh metrics (R)" aria-label="Refresh metrics"${attr("disabled", refreshing, true)}><span${attr_class(`inline-flex ${""}`)}>`);
    Icon($$renderer2, { name: "refresh", size: 15 });
    $$renderer2.push(`<!----></span></button> <button type="button"${attr_class(clsx(pill))}>`);
    Icon($$renderer2, { name: "plus", size: 13 });
    $$renderer2.push(`<!----> Add host</button></div></div> `);
    if (store_get($$store_subs ??= {}, "$serverCards", serverCards).length === 0) {
      $$renderer2.push("<!--[0-->");
      $$renderer2.push(`<div class="flex flex-col items-center justify-center gap-2 py-20 text-center"><p class="font-medium">No servers yet</p> <p class="text-sm text-muted">Add a host, or import one from your SSH config, to see it here.</p> <button type="button" class="inline-flex items-center gap-1.5 rounded-full border border-default px-2.5 py-1 text-xs font-medium text-muted transition hover:border-strong hover:bg-accent hover:text-accent-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus mt-2">`);
      Icon($$renderer2, { name: "plus", size: 13 });
      $$renderer2.push(`<!----> Add host</button></div>`);
    } else if (visibleCards().length === 0) {
      $$renderer2.push("<!--[1-->");
      $$renderer2.push(`<div class="flex flex-col items-center justify-center gap-2 py-20 text-center"><p class="text-sm text-muted">No hosts match “${escape_html(query)}”.</p></div>`);
    } else if (store_get($$store_subs ??= {}, "$dashboardView", dashboardView).groupByTag) {
      $$renderer2.push("<!--[2-->");
      $$renderer2.push(`<div class="flex flex-col gap-6"><!--[-->`);
      const each_array_6 = ensure_array_like(groups());
      for (let g = 0, $$length = each_array_6.length; g < $$length; g++) {
        let group = each_array_6[g];
        const key = group.tag ?? "";
        const open = searching() || !store_get($$store_subs ??= {}, "$dashboardView", dashboardView).collapsed.includes(key);
        $$renderer2.push(`<section${attr("aria-label", `${stringify(group.tag ?? "Untagged")} hosts`)}><h2 class="mb-3"><button type="button" class="flex w-full items-center gap-2 rounded-lg text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"${attr("aria-expanded", open)}${attr("aria-controls", `dashboard-section-${stringify(g)}`)}${attr("disabled", searching(), true)}><span${attr_class(`inline-flex text-faint transition-transform ${open ? "" : "-rotate-90"}`)}>`);
        Icon($$renderer2, { name: "chevron", size: 14 });
        $$renderer2.push(`<!----></span> <span${attr_class(`truncate text-sm font-semibold ${group.tag === null ? "italic text-muted" : ""}`)}>${escape_html(group.tag ?? "Untagged")}</span> <span class="text-xs tabular-nums text-faint">${escape_html(group.cards.length)}</span> <span class="flex-1 border-t border-default"></span></button></h2> <div${attr("id", `dashboard-section-${stringify(g)}`)} data-cards=""${attr_class(`${open ? "grid" : "hidden"} gap-4 [grid-template-columns:repeat(auto-fill,minmax(24rem,1fr))]`)}><!--[-->`);
        const each_array_7 = ensure_array_like(group.cards);
        for (let i = 0, $$length2 = each_array_7.length; i < $$length2; i++) {
          let card = each_array_7[i];
          serverCard($$renderer2, card, group.cards);
        }
        $$renderer2.push(`<!--]--></div></section>`);
      }
      $$renderer2.push(`<!--]--></div>`);
    } else {
      $$renderer2.push("<!--[-1-->");
      $$renderer2.push(`<div data-cards="" class="grid gap-4 [grid-template-columns:repeat(auto-fill,minmax(24rem,1fr))]"><!--[-->`);
      const each_array_8 = ensure_array_like(visibleCards());
      for (let i = 0, $$length = each_array_8.length; i < $$length; i++) {
        let card = each_array_8[i];
        serverCard($$renderer2, card, visibleCards());
      }
      $$renderer2.push(`<!--]--></div>`);
    }
    $$renderer2.push(`<!--]--> <p id="dashboard-reorder-help" class="sr-only">Drag, or press the arrow keys, Home or End, to move the card.</p> <p class="sr-only" aria-live="polite">${escape_html(announcement)}</p> `);
    {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--></section>  `);
    {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]-->`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function filterSnippets(list, query) {
  const q = query.trim().toLowerCase();
  if (!q) return list;
  return list.filter(
    (s) => s.name.toLowerCase().includes(q) || s.command.toLowerCase().includes(q) || (s.tags ?? []).some((t) => t.toLowerCase().includes(q))
  );
}
function SnippetResults($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    function dot(entry) {
      if (entry.pending) return "unknown";
      return entry.ok ? "ok" : "crit";
    }
    function state(entry) {
      if (entry.pending) return "running";
      return entry.ok ? "ok" : "failed";
    }
    if (store_get($$store_subs ??= {}, "$snippetRun", snippetRun) && !store_get($$store_subs ??= {}, "$snippetRun", snippetRun).dismissed) {
      $$renderer2.push("<!--[0-->");
      const run = store_get($$store_subs ??= {}, "$snippetRun", snippetRun);
      Modal($$renderer2, {
        label: "Snippet results",
        onClose: clearRun,
        children: ($$renderer3) => {
          $$renderer3.push(`<header class="border-b border-default px-5 py-3.5"><h2 class="truncate text-sm font-semibold">Results — “${escape_html(run.snippetName)}”</h2></header> <div class="min-h-0 flex-1 space-y-3 overflow-y-auto px-5 py-4"><!--[-->`);
          const each_array = ensure_array_like(run.entries);
          for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
            let entry = each_array[$$index];
            $$renderer3.push(`<div class="rounded-lg border border-default"><div class="flex items-center gap-2.5 border-b border-default px-3 py-2">`);
            StatusDot($$renderer3, {
              status: dot(entry),
              label: `${stringify(entry.hostName)} ${stringify(state(entry))}`
            });
            $$renderer3.push(`<!----> <span class="min-w-0 flex-1 truncate text-sm font-medium">${escape_html(entry.hostName)}</span> <span class="shrink-0 text-[11px] uppercase tracking-wider text-faint">${escape_html(state(entry))}</span></div> `);
            if (entry.pending) {
              $$renderer3.push("<!--[0-->");
              $$renderer3.push(`<p class="px-3 py-2 text-xs text-faint">Running…</p>`);
            } else if (entry.output.trim()) {
              $$renderer3.push("<!--[1-->");
              $$renderer3.push(`<pre${attr_class(`max-h-52 select-text overflow-auto whitespace-pre-wrap break-words px-3 py-2 font-mono text-xs ${entry.ok ? "text-muted" : "text-status-crit"}`)}>${escape_html(entry.ok ? entry.output : store_get($$store_subs ??= {}, "$maskText", maskText)(entry.output))}</pre>`);
            } else {
              $$renderer3.push("<!--[-1-->");
              $$renderer3.push(`<p class="px-3 py-2 text-xs text-faint">(no output)</p>`);
            }
            $$renderer3.push(`<!--]--></div>`);
          }
          $$renderer3.push(`<!--]--></div> <footer class="flex justify-end border-t border-default px-5 py-3">`);
          Button($$renderer3, {
            variant: "secondary",
            onclick: clearRun,
            children: ($$renderer4) => {
              $$renderer4.push(`<!---->Close`);
            }
          });
          $$renderer3.push(`<!----></footer>`);
        }
      });
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]-->`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function Snippets($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let query = "";
    const filtered = derived$1(() => filterSnippets(store_get($$store_subs ??= {}, "$snippets", snippets), query));
    const search = "w-full rounded-lg bg-surface-inset px-3 py-2 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-focus placeholder:text-faint";
    const pill = "inline-flex items-center gap-1.5 rounded-full border border-default px-2.5 py-1 text-xs font-medium text-muted transition hover:border-strong hover:bg-accent hover:text-accent-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";
    const iconBtn = "grid h-8 w-8 place-items-center rounded-lg text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";
    $$renderer2.push(`<section class="flex h-full flex-col px-6 pb-6 pt-3"><div class="mb-5 flex items-center gap-3"><h1 class="text-lg font-semibold tracking-tight">Snippets</h1> <div class="ml-auto w-full max-w-xs"><input${attr("value", query)}${attr_class(clsx(search))} placeholder="Search snippets…" aria-label="Search snippets"/></div> <button type="button"${attr_class(clsx(pill))}>`);
    Icon($$renderer2, { name: "plus", size: 13 });
    $$renderer2.push(`<!----> New snippet</button></div> `);
    if (filtered().length === 0) {
      $$renderer2.push("<!--[0-->");
      $$renderer2.push(`<div class="flex flex-1 flex-col items-center justify-center gap-2 text-center">`);
      if (store_get($$store_subs ??= {}, "$snippets", snippets).length === 0) {
        $$renderer2.push("<!--[0-->");
        $$renderer2.push(`<p class="font-medium">No snippets yet</p> <p class="text-sm text-muted">Save a command to run it on your hosts in one click.</p> <button type="button" class="inline-flex items-center gap-1.5 rounded-full border border-default px-2.5 py-1 text-xs font-medium text-muted transition hover:border-strong hover:bg-accent hover:text-accent-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus mt-2">`);
        Icon($$renderer2, { name: "plus", size: 13 });
        $$renderer2.push(`<!----> New snippet</button>`);
      } else {
        $$renderer2.push("<!--[-1-->");
        $$renderer2.push(`<p class="text-sm text-muted">No snippets match “${escape_html(query)}”.</p>`);
      }
      $$renderer2.push(`<!--]--></div>`);
    } else {
      $$renderer2.push("<!--[-1-->");
      $$renderer2.push(`<ul class="min-h-0 flex-1 space-y-2 overflow-y-auto"><!--[-->`);
      const each_array = ensure_array_like(filtered());
      for (let i = 0, $$length = each_array.length; i < $$length; i++) {
        let snippet = each_array[i];
        $$renderer2.push(`<li>`);
        Surface($$renderer2, {
          class: "flex items-center gap-4 p-4",
          children: ($$renderer3) => {
            $$renderer3.push(`<div class="min-w-0 flex-1"><div class="flex flex-wrap items-center gap-2"><span class="truncate font-medium"${attr("title", snippet.name)}>${escape_html(snippet.name)}</span> `);
            Chip($$renderer3, {
              children: ($$renderer4) => {
                $$renderer4.push(`<!---->${escape_html(snippet.scope === "host" && snippet.host ? `host · ${snippet.host}` : "global")}`);
              }
            });
            $$renderer3.push(`<!----> <!--[-->`);
            const each_array_1 = ensure_array_like(snippet.tags ?? []);
            for (let t = 0, $$length2 = each_array_1.length; t < $$length2; t++) {
              let tag = each_array_1[t];
              Chip($$renderer3, {
                variant: "outline",
                children: ($$renderer4) => {
                  $$renderer4.push(`<!---->${escape_html(tag)}`);
                }
              });
            }
            $$renderer3.push(`<!--]--></div> <div class="mt-1 truncate font-mono text-xs text-muted"${attr("title", snippet.command)}>${escape_html(snippet.command)}</div></div> <div class="flex shrink-0 items-center gap-1.5"><button type="button"${attr_class(clsx(pill))}${attr("title", `Run ${stringify(snippet.name)}`)}${attr("aria-label", `Run ${stringify(snippet.name)}`)}>`);
            Icon($$renderer3, { name: "play", size: 12 });
            $$renderer3.push(`<!----> Run</button> <button type="button"${attr_class(clsx(iconBtn))}${attr("title", `Edit ${stringify(snippet.name)}`)}${attr("aria-label", `Edit ${stringify(snippet.name)}`)}>`);
            Icon($$renderer3, { name: "edit", size: 15 });
            $$renderer3.push(`<!----></button> <button type="button"${attr_class(clsx(iconBtn))}${attr("title", `Delete ${stringify(snippet.name)}`)}${attr("aria-label", `Delete ${stringify(snippet.name)}`)}>`);
            Icon($$renderer3, { name: "trash", size: 15 });
            $$renderer3.push(`<!----></button></div>`);
          }
        });
        $$renderer2.push(`<!----></li>`);
      }
      $$renderer2.push(`<!--]--></ul>`);
    }
    $$renderer2.push(`<!--]--></section> `);
    {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--> `);
    SnippetResults($$renderer2);
    $$renderer2.push(`<!---->`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
const config = writable(null);
const generalConfigStore = {
  subscribe: config.subscribe,
  get value() {
    return get(config);
  }
};
function traySwitch($$renderer, label, hint, on, enabled, toggle) {
  $$renderer.push(`<div class="flex items-center justify-between gap-4"><div class="min-w-0"><p class="text-sm">${escape_html(label)}</p> <p class="text-xs text-muted">${escape_html(hint)}</p></div> <button type="button" role="switch"${attr("aria-checked", on)}${attr("aria-label", label)}${attr("disabled", !enabled, true)}${attr_class(`relative h-6 w-11 shrink-0 rounded-full transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${on ? "bg-accent" : "bg-surface-inset"}`)}><span${attr_class(`absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow-soft transition-[left] ${on ? "left-[1.375rem]" : "left-0.5"}`)}></span></button></div>`);
}
function Settings($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    const formatInterval = (secs) => secs < 60 ? `${secs}s` : `${secs / 60}m`;
    let editorSelection = "";
    let largeFileMb = 5;
    let promptLargeFiles = true;
    let autoUploadExternal = false;
    let check = { kind: "idle" };
    const RIGHT_CLICK_LABELS = {
      paste: "Paste",
      copyOrPaste: "Copy or paste",
      menu: "Menu",
      off: "Nothing"
    };
    const RIGHT_CLICK_HINTS = {
      paste: "Always pastes the clipboard, as in PuTTY.",
      copyOrPaste: "Copies the selection if there is one, otherwise pastes — as in Windows Terminal.",
      menu: "Opens a menu: Copy, Paste, Copy all, Select all.",
      off: "Right-click does nothing in the terminal."
    };
    const copyKeys = isMac ? "Cmd+C, Ctrl+Insert" : "Ctrl+Shift+C, Ctrl+Insert";
    const pasteKeys = isMac ? "Cmd+V, Shift+Insert" : "Ctrl+Shift+V, Shift+Insert";
    const segState = (active) => active ? "bg-accent text-accent-fg" : "text-muted hover:bg-surface-inset hover:text-fg";
    $$renderer2.push(`<section class="mx-auto min-h-full max-w-2xl p-6"><h1 class="mb-5 text-lg font-semibold tracking-tight">Settings</h1> <div class="space-y-4">`);
    Surface($$renderer2, {
      class: "p-5",
      children: ($$renderer3) => {
        $$renderer3.push(`<h2 class="mb-3 text-sm font-semibold">Appearance</h2> <div class="flex items-center justify-between gap-4"><div><p class="text-sm">Theme</p> <p class="text-xs text-muted">Mirrors the sidebar toggle.</p></div> <div class="flex gap-1 rounded-xl bg-surface-inset p-1"><button type="button"${attr_class(`rounded-lg px-3 py-1.5 text-sm transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${stringify(segState(store_get($$store_subs ??= {}, "$theme", theme) === "light"))}`)}${attr("aria-pressed", store_get($$store_subs ??= {}, "$theme", theme) === "light")}><span class="flex items-center gap-1.5">`);
        Icon($$renderer3, { name: "sun", size: 14 });
        $$renderer3.push(`<!----> Light</span></button> <button type="button"${attr_class(`rounded-lg px-3 py-1.5 text-sm transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${stringify(segState(store_get($$store_subs ??= {}, "$theme", theme) === "dark"))}`)}${attr("aria-pressed", store_get($$store_subs ??= {}, "$theme", theme) === "dark")}><span class="flex items-center gap-1.5">`);
        Icon($$renderer3, { name: "moon", size: 14 });
        $$renderer3.push(`<!----> Dark</span></button></div></div>`);
      }
    });
    $$renderer2.push(`<!----> `);
    Surface($$renderer2, {
      class: "p-5",
      children: ($$renderer3) => {
        $$renderer3.push(`<h2 class="mb-3 text-sm font-semibold">Privacy</h2> <div class="flex items-center justify-between gap-4"><div class="min-w-0"><p class="text-sm">Streamer mode</p> <p class="text-xs text-muted">Mask host addresses with realistic fakes, so real IPs stay off-screen while recording.</p></div> <button type="button" role="switch"${attr("aria-checked", store_get($$store_subs ??= {}, "$streamerMode", streamerMode))} aria-label="Streamer mode"${attr_class(`relative h-6 w-11 shrink-0 rounded-full transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${store_get($$store_subs ??= {}, "$streamerMode", streamerMode) ? "bg-accent" : "bg-surface-inset"}`)}><span${attr_class(`absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow-soft transition-[left] ${store_get($$store_subs ??= {}, "$streamerMode", streamerMode) ? "left-[1.375rem]" : "left-0.5"}`)}></span></button></div>`);
      }
    });
    $$renderer2.push(`<!----> `);
    Surface($$renderer2, {
      class: "p-5",
      children: ($$renderer3) => {
        $$renderer3.push(`<div class="mb-3 flex items-center justify-between gap-4"><h2 class="text-sm font-semibold">Copy &amp; paste</h2> <button type="button" class="text-xs text-muted transition hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus">Reset to PuTTY defaults</button></div> <div class="space-y-4">`);
        traySwitch($$renderer3, "Copy on select", "Selecting text in a terminal copies it right away — drag, double-click a word, triple-click a line.", store_get($$store_subs ??= {}, "$clipboardPrefs", clipboardPrefs).copyOnSelect, true);
        $$renderer3.push(`<!----> <div class="flex items-center justify-between gap-4 border-t border-default pt-4"><div class="min-w-0"><p class="text-sm">Right-click</p> <p class="text-xs text-muted">${escape_html(RIGHT_CLICK_HINTS[store_get($$store_subs ??= {}, "$clipboardPrefs", clipboardPrefs).rightClick])}</p></div> <div class="flex flex-wrap justify-end gap-1 rounded-xl bg-surface-inset p-1"><!--[-->`);
        const each_array = ensure_array_like(Object.keys(RIGHT_CLICK_LABELS));
        for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
          let option = each_array[$$index];
          $$renderer3.push(`<button type="button"${attr_class(`rounded-lg px-3 py-1.5 text-sm transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${stringify(segState(store_get($$store_subs ??= {}, "$clipboardPrefs", clipboardPrefs).rightClick === option))}`)}${attr("aria-pressed", store_get($$store_subs ??= {}, "$clipboardPrefs", clipboardPrefs).rightClick === option)}>${escape_html(RIGHT_CLICK_LABELS[option])}</button>`);
        }
        $$renderer3.push(`<!--]--></div></div> <div class="border-t border-default pt-4">`);
        traySwitch($$renderer3, "Middle-click pastes", "Click the mouse wheel to paste the clipboard.", store_get($$store_subs ??= {}, "$clipboardPrefs", clipboardPrefs).middleClickPaste, true);
        $$renderer3.push(`<!----></div> `);
        traySwitch($$renderer3, "Trim trailing spaces", "Strip the padding at the end of each copied line.", store_get($$store_subs ??= {}, "$clipboardPrefs", clipboardPrefs).trimTrailingWhitespace, true);
        $$renderer3.push(`<!----> `);
        traySwitch($$renderer3, "Confirm multi-line paste", "Ask first when a paste contains a line break, since the shell would run it immediately.", store_get($$store_subs ??= {}, "$clipboardPrefs", clipboardPrefs).confirmMultiLinePaste, true);
        $$renderer3.push(`<!----> <p class="border-t border-default pt-4 text-xs text-muted">Copy: ${escape_html(copyKeys)}. Paste: ${escape_html(pasteKeys)}. Copy all (the whole scrollback):
          ${escape_html(isMac ? "Cmd+Shift+A" : "Ctrl+Shift+A")}, or Ctrl+right-click for the menu. When a
          remote app uses the mouse (vim, tmux, htop), hold Shift to select or paste.</p></div>`);
      }
    });
    $$renderer2.push(`<!----> `);
    Surface($$renderer2, {
      class: "p-5",
      children: ($$renderer3) => {
        $$renderer3.push(`<h2 class="mb-3 text-sm font-semibold">Dashboard</h2> <div class="flex items-center justify-between gap-4"><div><p class="text-sm">Auto-refresh interval</p> <p class="text-xs text-muted">How often the dashboard forces a metric refresh.</p></div> <div class="flex flex-wrap justify-end gap-1 rounded-xl bg-surface-inset p-1"><!--[-->`);
        const each_array_1 = ensure_array_like(REFRESH_OPTIONS);
        for (let $$index_1 = 0, $$length = each_array_1.length; $$index_1 < $$length; $$index_1++) {
          let secs = each_array_1[$$index_1];
          $$renderer3.push(`<button type="button"${attr_class(`rounded-lg px-3 py-1.5 text-sm transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus tabular-nums ${stringify(segState(store_get($$store_subs ??= {}, "$refreshInterval", refreshInterval) === secs))}`)}${attr("aria-pressed", store_get($$store_subs ??= {}, "$refreshInterval", refreshInterval) === secs)}>${escape_html(formatInterval(secs))}</button>`);
        }
        $$renderer3.push(`<!--]--></div></div> <div class="mt-4 flex items-center justify-between gap-4 border-t border-default pt-4"><div><p class="text-sm">Notification auto-dismiss</p> <p class="text-xs text-muted">How long status-bar notifications stay visible before clearing.</p></div> <div class="flex flex-wrap justify-end gap-1 rounded-xl bg-surface-inset p-1"><!--[-->`);
        const each_array_2 = ensure_array_like(NOTIFICATION_TIMEOUT_OPTIONS);
        for (let $$index_2 = 0, $$length = each_array_2.length; $$index_2 < $$length; $$index_2++) {
          let ms = each_array_2[$$index_2];
          $$renderer3.push(`<button type="button"${attr_class(`rounded-lg px-3 py-1.5 text-sm transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus tabular-nums ${stringify(segState(store_get($$store_subs ??= {}, "$notificationTimeout", notificationTimeout) === ms))}`)}${attr("aria-pressed", store_get($$store_subs ??= {}, "$notificationTimeout", notificationTimeout) === ms)}>${escape_html(ms === 0 ? "Manual" : `${ms / 1e3}s`)}</button>`);
        }
        $$renderer3.push(`<!--]--></div></div>`);
      }
    });
    $$renderer2.push(`<!----> `);
    Surface($$renderer2, {
      class: "p-5",
      children: ($$renderer3) => {
        $$renderer3.push(`<h2 class="mb-3 text-sm font-semibold">Window</h2> <div class="space-y-4">`);
        if (!isMac) {
          $$renderer3.push("<!--[0-->");
          traySwitch(
            $$renderer3,
            "Minimize to tray",
            store_get($$store_subs ??= {}, "$traySupport", traySupport).available && !store_get($$store_subs ??= {}, "$traySupport", traySupport).minimize ? "Not on Wayland, which never tells an app its window was minimized." : "Minimizing hides the window; the tray icon brings it back.",
            store_get($$store_subs ??= {}, "$trayBehavior", trayBehavior).minimizeToTray && store_get($$store_subs ??= {}, "$traySupport", traySupport).minimize,
            store_get($$store_subs ??= {}, "$traySupport", traySupport).minimize
          );
        } else {
          $$renderer3.push("<!--[-1-->");
        }
        $$renderer3.push(`<!--]--> `);
        traySwitch($$renderer3, isMac ? "Close to the menu bar" : "Close to tray", "Closing the window keeps ValkyrieSSH running — terminals, transfers and tunnels stay connected. Quit from the icon.", store_get($$store_subs ??= {}, "$trayBehavior", trayBehavior).closeToTray && store_get($$store_subs ??= {}, "$traySupport", traySupport).available, store_get($$store_subs ??= {}, "$traySupport", traySupport).available);
        $$renderer3.push(`<!----> `);
        if (!store_get($$store_subs ??= {}, "$traySupport", traySupport).available) {
          $$renderer3.push("<!--[0-->");
          $$renderer3.push(`<p class="text-xs text-status-warn">This desktop has no system tray, so the window closes and minimizes as usual.</p>`);
        } else if (store_get($$store_subs ??= {}, "$trayBehavior", trayBehavior).minimizeToTray || store_get($$store_subs ??= {}, "$trayBehavior", trayBehavior).closeToTray) {
          $$renderer3.push("<!--[1-->");
          $$renderer3.push(`<p class="text-xs text-muted">No icon in sight? Opening ValkyrieSSH again brings the window back.</p>`);
        } else {
          $$renderer3.push("<!--[-1-->");
        }
        $$renderer3.push(`<!--]--> `);
        traySwitch($$renderer3, "Ask before quitting", "When terminals, transfers, tunnels or snippet runs are still open.", store_get($$store_subs ??= {}, "$confirmQuit", confirmQuit), true);
        $$renderer3.push(`<!----></div>`);
      }
    });
    $$renderer2.push(`<!----> `);
    Surface($$renderer2, {
      class: "p-5",
      children: ($$renderer3) => {
        $$renderer3.push(`<h2 class="mb-4 text-sm font-semibold">File Editing</h2> `);
        if (generalConfigStore.value) {
          $$renderer3.push("<!--[0-->");
          $$renderer3.push(`<div class="space-y-4"><div class="space-y-2"><label for="external-editor" class="text-sm font-medium">External editor</label> <input id="external-editor"${attr("value", editorSelection)} placeholder="zed --wait" class="w-full rounded-lg border border-default bg-surface px-3 py-2 font-mono text-sm"/> <p class="text-xs text-muted">Command used for editing large remote files.</p> <p class="font-mono text-xs text-faint">Examples: zed --wait · code --wait · nvim · hx · fresh</p></div> <div><label for="large-file-threshold" class="mb-1 block text-sm">Large file threshold</label> <div class="flex items-center gap-2"><input id="large-file-threshold" type="number" min="1" max="1024"${attr("value", largeFileMb)} class="w-28 rounded-lg border border-default bg-surface px-3 py-2 text-sm"/> <span class="text-sm text-muted">MB</span></div> <div class="mt-4 border-t border-default pt-4 space-y-4"><label class="flex items-center justify-between gap-4"><div><p class="text-sm">Prompt before downloading large remote files</p> <p class="text-xs text-muted">Confirm before a large remote file is downloaded for external editing.</p></div> <input type="checkbox"${attr("checked", promptLargeFiles, true)} class="h-4 w-4"/></label> <label class="flex items-center justify-between gap-4"><div><p class="text-sm">Auto-upload after external edit</p> <p class="text-xs text-muted">Skip the confirmation dialog and upload/save automatically.</p></div> <input type="checkbox"${attr("checked", autoUploadExternal, true)} class="h-4 w-4"/></label></div></div></div>`);
        } else {
          $$renderer3.push("<!--[-1-->");
        }
        $$renderer3.push(`<!--]-->`);
      }
    });
    $$renderer2.push(`<!----> `);
    Surface($$renderer2, {
      class: "p-5",
      children: ($$renderer3) => {
        $$renderer3.push(`<h2 class="mb-3 text-sm font-semibold">Updates</h2> <div class="space-y-4"><div class="flex items-center justify-between gap-4"><div><p class="text-sm">Check for updates on startup</p> <p class="text-xs text-muted">Look for a newer release when the app launches.</p></div> <button type="button" role="switch"${attr("aria-checked", false)} aria-label="Check for updates on startup"${attr("disabled", true, true)}${attr_class(`relative h-6 w-11 shrink-0 rounded-full transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${"bg-surface-inset"}`)}><span${attr_class(`absolute top-0.5 h-5 w-5 rounded-full bg-surface shadow-soft transition-[left] ${"left-0.5"}`)}></span></button></div> <div class="flex items-center justify-between gap-4 border-t border-default pt-4"><div class="min-w-0"><p class="text-sm">Manual check</p> <p class="text-xs text-muted">`);
        {
          $$renderer3.push("<!--[-1-->");
          $$renderer3.push(`Check GitHub for a newer release.`);
        }
        $$renderer3.push(`<!--]--></p></div> <button type="button" class="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"${attr("disabled", check.kind === "checking", true)}>`);
        Icon($$renderer3, { name: "refresh", size: 14 });
        $$renderer3.push(`<!----> Check now</button></div></div>`);
      }
    });
    $$renderer2.push(`<!----> `);
    {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--></div></section>`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function trimCopied(text) {
  return text.replace(/[ \t]+(?=\r?\n|$)/g, "");
}
new TextDecoder("utf-8");
function TerminalView($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    let { active } = $$props;
    new TextEncoder();
    Promise.resolve();
    let term;
    let destroyed = false;
    let scrolled = false;
    const errText = (err) => err instanceof Error ? err.message : String(err);
    function copySelection() {
      if (!term?.hasSelection()) return false;
      let text = term.getSelection();
      if (clipboardPrefs.get().trimTrailingWhitespace) text = trimCopied(text);
      if (!text) return false;
      clipboardWriteText(text).catch((err) => lastError.set(`Copy failed: ${errText(err)}`));
      return true;
    }
    let toastTimer;
    function onMenuKey(e) {
    }
    function onMenuOutside(e) {
    }
    let autoCopied = false;
    function onMouseUp(e) {
      if (e.button !== 0 || destroyed || !clipboardPrefs.get().copyOnSelect) return;
      setTimeout(
        () => {
          if (!autoCopied && copySelection()) autoCopied = true;
        },
        0
      );
    }
    onDestroy(() => {
      destroyed = true;
      window.removeEventListener("mouseup", onMouseUp);
      window.removeEventListener("keydown", onMenuKey, true);
      window.removeEventListener("mousedown", onMenuOutside, true);
      clearTimeout(toastTimer);
      term?.dispose();
      term = void 0;
    });
    $$renderer2.push(`<div${attr_class("absolute inset-0 overflow-hidden bg-surface", void 0, {
      "hidden": (
        // Becoming visible: a hidden container measured 0, so refit and take focus. Also
        // when a dialog or the palette closes, and when the active tab is clicked again,
        // which moves focus to the tab without changing `active`. The keyboard check runs
        // in the frame, since a dialog can open before it.
        // An open find bar keeps the keyboard it had when the tab was left.
        !active
      )
    })}><div class="h-full w-full" style="padding: max(var(--titlebar-h), 0.75rem) 0.5rem 1rem;"><div${attr_class("h-full w-full svelte-1j9kiw4", void 0, { "term-fade": scrolled })}></div></div> `);
    {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--> `);
    {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--></div> `);
    {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--> `);
    {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]-->`);
  });
}
function SftpPane($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let {
      title,
      side,
      pane,
      dropActive = false,
      dropDir,
      onNavigate,
      onToggleMark,
      onPreview,
      onDragStart,
      toolbar
      /** The pane is the target of a drag in progress. */
      /** The folder row under the pointer while this pane is the drop target. */
    } = $$props;
    const modifiedCol = "hidden min-w-36 shrink-0 whitespace-nowrap text-right lg:inline";
    $$renderer2.push(`<section${attr("aria-label", title)}${attr("aria-busy", pane.loading)}${attr("data-pane", side)}${attr_class(`flex min-h-0 min-w-0 flex-1 flex-col transition ${dropActive ? "bg-surface-inset ring-2 ring-inset ring-accent" : ""}`)}><header class="shrink-0 border-b border-default px-3 py-2.5"><div class="flex items-center justify-between gap-2"><h2${attr("title", title)} class="truncate text-xs font-semibold uppercase tracking-[0.14em] text-muted">${escape_html(title)}</h2> <div class="flex shrink-0 items-center gap-1">`);
    toolbar?.($$renderer2);
    $$renderer2.push(`<!----></div></div> <div class="mt-1 flex items-center gap-2 text-xs text-faint"><span class="min-w-0 truncate font-mono"${attr("title", pane.path)}>${escape_html(pane.path || "—")}</span> `);
    if (pane.loading && pane.entries.length > 0) {
      $$renderer2.push("<!--[0-->");
      $$renderer2.push(`<span class="shrink-0">Loading…</span>`);
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]--></div></header> <div class="min-h-0 flex-1 overflow-y-auto px-1.5 py-1.5">`);
    if (pane.error) {
      $$renderer2.push("<!--[0-->");
      $$renderer2.push(`<p class="px-2 py-6 text-center text-sm text-status-crit">${escape_html(store_get($$store_subs ??= {}, "$maskText", maskText)(pane.error))}</p>`);
    } else if (pane.loading && pane.entries.length === 0) {
      $$renderer2.push("<!--[1-->");
      $$renderer2.push(`<p class="px-2 py-6 text-center text-sm text-faint">Loading…</p>`);
    } else if (pane.entries.length === 0) {
      $$renderer2.push("<!--[2-->");
      $$renderer2.push(`<p class="px-2 py-6 text-center text-sm text-faint">Empty directory</p>`);
    } else {
      $$renderer2.push("<!--[-1-->");
      $$renderer2.push(`<div class="flex items-center gap-2 px-2 pb-1 pl-[2.125rem] text-[0.65rem] font-semibold uppercase tracking-[0.12em] text-faint" aria-hidden="true"><span class="min-w-0 flex-1 pl-[1.4rem]">Name</span> <span class="shrink-0">Size</span> <span${attr_class(clsx(modifiedCol))}>Modified</span></div> <ul${attr_class(`space-y-0.5 transition-opacity ${pane.loading ? "opacity-50" : ""}`)}><!--[-->`);
      const each_array = ensure_array_like(pane.entries);
      for (let i = 0, $$length = each_array.length; i < $$length; i++) {
        let entry = each_array[i];
        const isParent = entry.name === "..";
        const marked = pane.marked.has(entry.path);
        const dropHere = dropActive && entry.isDir && dropDir === entry.path;
        $$renderer2.push(`<li${attr_class(`flex items-center gap-1.5 rounded ${dropHere ? "ring-2 ring-accent" : ""}`)}${attr("data-dir-path", entry.isDir ? entry.path : void 0)}>`);
        if (isParent) {
          $$renderer2.push("<!--[0-->");
          $$renderer2.push(`<span class="h-4 w-4 shrink-0"></span>`);
        } else {
          $$renderer2.push("<!--[-1-->");
          $$renderer2.push(`<button type="button" role="checkbox"${attr("aria-checked", marked)}${attr("aria-label", `Mark ${stringify(entry.name)}`)}${attr_class(`grid h-4 w-4 shrink-0 place-items-center rounded border transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus ${marked ? "border-accent bg-accent text-accent-fg" : "border-strong text-transparent"}`)}>`);
          if (marked) {
            $$renderer2.push("<!--[0-->");
            Icon($$renderer2, { name: "check", size: 11 });
          } else {
            $$renderer2.push("<!--[-1-->");
          }
          $$renderer2.push(`<!--]--></button>`);
        }
        $$renderer2.push(`<!--]--> <button type="button" class="flex w-full min-w-0 items-center gap-2 rounded px-2 py-1.5 text-left text-sm transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus text-muted hover:bg-surface-inset hover:text-fg"${attr("title", entry.name)}>`);
        Icon($$renderer2, { name: entry.isDir ? "folder" : "file", size: 15 });
        $$renderer2.push(`<!----> <span${attr_class(`min-w-0 flex-1 truncate ${entry.isDir ? "font-medium text-fg" : ""}`)}>${escape_html(entry.name)}</span> `);
        if (!entry.isDir) {
          $$renderer2.push("<!--[0-->");
          $$renderer2.push(`<span class="shrink-0 tabular-nums text-xs text-faint">${escape_html(formatBytes(entry.size))}</span>`);
        } else {
          $$renderer2.push("<!--[-1-->");
        }
        $$renderer2.push(`<!--]--> `);
        if (!isParent) {
          $$renderer2.push("<!--[0-->");
          $$renderer2.push(`<span class="hidden min-w-36 shrink-0 whitespace-nowrap text-right lg:inline tabular-nums text-xs text-faint"${attr("title", entry.modified != null ? `Modified ${formatDate(entry.modified, true)}` : void 0)}>${escape_html(formatDate(entry.modified))}</span>`);
        } else {
          $$renderer2.push("<!--[-1-->");
        }
        $$renderer2.push(`<!--]--></button></li>`);
      }
      $$renderer2.push(`<!--]--></ul>`);
    }
    $$renderer2.push(`<!--]--></div></section>`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
const sameTab = (tab, source, path) => {
  if (tab.path !== path) return false;
  if (source.kind === "local") {
    return tab.source.kind === "local";
  }
  return tab.source.kind === "remote" && tab.source.sessionId === source.sessionId;
};
function createFileEditors() {
  const { subscribe, update } = writable([]);
  const openInternal = (source, path) => {
    update((tabs) => {
      if (tabs.some((t) => sameTab(t, source, path))) return tabs;
      return [
        ...tabs,
        {
          source,
          path,
          name: path.split(/[\\/]/).pop() ?? path,
          content: "",
          original: "",
          loading: true,
          saving: false,
          dirty: false
        }
      ];
    });
  };
  const mutate = (source, path, fn) => {
    update((tabs) => tabs.map((t) => sameTab(t, source, path) ? fn(t) : t));
  };
  return {
    subscribe,
    async open(sessionId, path) {
      const source = { kind: "remote", sessionId };
      openInternal(source, path);
      const r = await commands.sftpReadFile(sessionId, path);
      if (r.status === "error") {
        this.error(source, path, r.error.message);
      }
    },
    async openLocal(path) {
      const source = { kind: "local" };
      openInternal(source, path);
      const r = await commands.localReadFile(path);
      if (r.status === "error") {
        this.error(source, path, r.error.message);
        return;
      }
      this.setContent(source, path, r.data);
    },
    close(source, path) {
      update((tabs) => tabs.filter((t) => !sameTab(t, source, path)));
    },
    setContent(source, path, content) {
      mutate(source, path, (t) => ({
        ...t,
        content,
        original: content,
        loading: false,
        dirty: false,
        error: void 0
      }));
    },
    edit(source, path, content) {
      mutate(source, path, (t) => ({
        ...t,
        content,
        dirty: content !== t.original
      }));
    },
    saving(source, path, saving) {
      mutate(source, path, (t) => ({ ...t, saving }));
    },
    saved(source, path) {
      mutate(source, path, (t) => ({
        ...t,
        saving: false,
        original: t.content,
        dirty: false
      }));
    },
    error(source, path, error) {
      mutate(source, path, (t) => ({
        ...t,
        loading: false,
        saving: false,
        error
      }));
    }
  };
}
createFileEditors();
function SftpView($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let { session, active } = $$props;
    let editorOpen = false;
    let split = 100;
    let rightPaneMode = "preview";
    const view = derived$1(() => void 0);
    let roots = [];
    const drive = derived$1(() => view() ? rootOf(view().local.path, roots) : "");
    let selectedDrive = "";
    async function switchDrive(root) {
      await refreshLocal();
      selectedDrive = drive();
    }
    const transfer = derived$1(() => view() ? transferState(view()) : void 0);
    const localMarked = derived$1(() => view() ? markedEntries(view().local) : []);
    const remoteMarked = derived$1(() => view() ? markedEntries(view().remote) : []);
    const singleRemoteMark = derived$1(() => remoteMarked().length === 1 ? remoteMarked()[0] : void 0);
    async function refreshLocal(path) {
      return;
    }
    function refreshRemote(path) {
      return;
    }
    onDestroy(() => {
    });
    function navigate(side, entry) {
      if (side === "local") void refreshLocal(entry.path);
      else refreshRemote(entry.path);
    }
    function toggleMark(side, path) {
    }
    async function preview(side, entry) {
      if (entry.isDir) {
        editorOpen = false;
        return;
      }
      editorOpen = true;
      rightPaneMode = "preview";
      split = 55;
      return;
    }
    let drag = null;
    let osDrop = null;
    function startPress(side, entry, e) {
      if (e.button !== 0 || !view() || !active) return;
      ({ side, entry, x: e.clientX, y: e.clientY });
    }
    function guarded(fn) {
      return (arg) => {
        fn(arg);
      };
    }
    function transferPercent(bytesDone, bytesTotal) {
      return bytesTotal > 0 ? Math.min(100, Math.round(bytesDone / bytesTotal * 100)) : 0;
    }
    const toolBtn = "inline-flex items-center gap-1 rounded-full border border-default px-2 py-1 text-xs font-medium text-muted transition hover:border-strong hover:bg-accent hover:text-accent-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:bg-transparent disabled:hover:text-muted disabled:hover:border-default";
    const driveSelect = "rounded-full border border-default bg-surface py-1 pl-2.5 text-xs font-medium text-muted transition hover:border-strong hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus";
    let $$settled = true;
    let $$inner_renderer;
    function $$render_inner($$renderer3) {
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]--> <div${attr_class(`absolute inset-0 flex flex-col bg-surface pt-[var(--titlebar-h)] ${active ? "" : "hidden"} ${""}`)}>`);
      if (!view()) {
        $$renderer3.push("<!--[1-->");
        $$renderer3.push(`<div class="flex flex-1 items-center justify-center p-10 text-center"><p class="text-sm text-muted">Connecting to ${escape_html(session.hostName)}…</p></div>`);
      } else {
        $$renderer3.push("<!--[-1-->");
        $$renderer3.push(`<div class="flex min-h-0 flex-1 flex-col"><div class="flex min-h-0 flex-1 overflow-hidden" role="group" aria-label="SFTP file browser"><div class="grid min-h-0 divide-x divide-default"${attr_style(`width: ${editorOpen ? `${split}%` : "100%"}; grid-template-columns: repeat(2, minmax(0, 1fr));`)}>`);
        {
          let toolbar = function($$renderer4) {
            if (roots.length > 1) {
              $$renderer4.push("<!--[0-->");
              Select($$renderer4, {
                class: driveSelect,
                "aria-label": "Local drive",
                title: "Switch drive",
                onchange: (e) => switchDrive(e.currentTarget.value),
                get value() {
                  return selectedDrive;
                },
                set value($$value) {
                  selectedDrive = $$value;
                  $$settled = false;
                },
                children: ($$renderer5) => {
                  if (!drive()) {
                    $$renderer5.push("<!--[0-->");
                    $$renderer5.option({ value: "", disabled: true }, ($$renderer6) => {
                      $$renderer6.push(`Drive`);
                    });
                  } else {
                    $$renderer5.push("<!--[-1-->");
                  }
                  $$renderer5.push(`<!--]--> <!--[-->`);
                  const each_array = ensure_array_like(roots);
                  for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
                    let root = each_array[$$index];
                    $$renderer5.option({ value: root }, ($$renderer6) => {
                      $$renderer6.push(`${escape_html(root.replace(/[\\/]$/, ""))}`);
                    });
                  }
                  $$renderer5.push(`<!--]-->`);
                },
                $$slots: { default: true }
              });
            } else {
              $$renderer4.push("<!--[-1-->");
            }
            $$renderer4.push(`<!--]--> <button type="button"${attr_class(clsx(toolBtn))} title="Upload marked files"${attr("disabled", localMarked().length === 0, true)}>`);
            Icon($$renderer4, { name: "upload", size: 13 });
            $$renderer4.push(`<!----> Upload</button> <button type="button"${attr_class(clsx(toolBtn))} title="Edit selected file"${attr("disabled", localMarked().length !== 1 || localMarked()[0].isDir, true)}>`);
            Icon($$renderer4, { name: "edit", size: 13 });
            $$renderer4.push(`<!----> Edit</button> <button type="button"${attr_class(clsx(toolBtn))} title="New folder">`);
            Icon($$renderer4, { name: "plus", size: 13 });
            $$renderer4.push(`<!----> Folder</button> <button type="button"${attr_class(clsx(toolBtn))} title="Rename"${attr("disabled", localMarked().length !== 1, true)}>`);
            Icon($$renderer4, { name: "edit", size: 13 });
            $$renderer4.push(`<!----></button> <button type="button"${attr_class(clsx(toolBtn))} title="Delete"${attr("disabled", localMarked().length === 0, true)}>`);
            Icon($$renderer4, { name: "trash", size: 13 });
            $$renderer4.push(`<!----></button> <button type="button"${attr_class(clsx(toolBtn))} title="Refresh">`);
            Icon($$renderer4, { name: "refresh", size: 13 });
            $$renderer4.push(`<!----></button>`);
          };
          SftpPane($$renderer3, {
            title: "Local",
            side: "local",
            pane: view().local,
            dropActive: drag?.target?.side === "local",
            dropDir: void 0,
            onNavigate: guarded((e) => navigate("local", e)),
            onToggleMark: (p) => toggleMark(),
            onPreview: guarded((e) => preview("local", e)),
            onDragStart: (entry, e) => startPress("local", entry, e),
            toolbar
          });
        }
        $$renderer3.push(`<!----> `);
        {
          let toolbar = function($$renderer4) {
            $$renderer4.push(`<button type="button"${attr_class(clsx(toolBtn))} title="Download marked files"${attr("disabled", remoteMarked().length === 0, true)}>`);
            Icon($$renderer4, { name: "download", size: 13 });
            $$renderer4.push(`<!----> Download</button> <button type="button"${attr_class(clsx(toolBtn))} title="Edit selected file"${attr("disabled", !singleRemoteMark() || singleRemoteMark().isDir, true)}>`);
            Icon($$renderer4, { name: "edit", size: 13 });
            $$renderer4.push(`<!----> Edit</button> <button type="button"${attr_class(clsx(toolBtn))} title="New folder">`);
            Icon($$renderer4, { name: "plus", size: 13 });
            $$renderer4.push(`<!----> Folder</button> <button type="button"${attr_class(clsx(toolBtn))} title="Rename"${attr("disabled", !singleRemoteMark(), true)}>`);
            Icon($$renderer4, { name: "edit", size: 13 });
            $$renderer4.push(`<!----></button> <button type="button"${attr_class(clsx(toolBtn))} title="Delete"${attr("disabled", remoteMarked().length === 0, true)}>`);
            Icon($$renderer4, { name: "trash", size: 13 });
            $$renderer4.push(`<!----></button> <button type="button"${attr_class(clsx(toolBtn))} title="Refresh">`);
            Icon($$renderer4, { name: "refresh", size: 13 });
            $$renderer4.push(`<!----></button>`);
          };
          SftpPane($$renderer3, {
            title: session.hostName,
            side: "remote",
            pane: view().remote,
            dropActive: osDrop != null,
            dropDir: osDrop?.row,
            onNavigate: guarded((e) => navigate("remote", e)),
            onToggleMark: (p) => toggleMark(),
            onPreview: guarded((e) => preview("remote", e)),
            onDragStart: (entry, e) => startPress("remote", entry, e),
            toolbar
          });
        }
        $$renderer3.push(`<!----></div> `);
        if (editorOpen) {
          $$renderer3.push("<!--[0-->");
          $$renderer3.push(`<div class="flex w-2 shrink-0 cursor-col-resize items-center justify-center bg-border hover:bg-border-strong" role="separator" aria-orientation="vertical" aria-label="Resize preview or editor pane"><div class="space-y-1"><div class="h-1 w-1 rounded-full bg-text-faint"></div> <div class="h-1 w-1 rounded-full bg-text-faint"></div> <div class="h-1 w-1 rounded-full bg-text-faint"></div></div></div> <div class="relative flex min-w-0 flex-1 flex-col border-l border-default bg-surface"><div class="flex shrink-0 items-center justify-between border-b border-default px-3 py-2"><div class="min-w-0"><div class="truncate font-mono text-sm">`);
          if (rightPaneMode === "preview") {
            $$renderer3.push("<!--[0-->");
            $$renderer3.push(`${escape_html(view().preview?.path?.split("/").pop() ?? "Preview")}`);
          } else {
            $$renderer3.push("<!--[-1-->");
            $$renderer3.push(`${escape_html("Editor")}`);
          }
          $$renderer3.push(`<!--]--></div> <div class="truncate text-xs text-muted">`);
          if (rightPaneMode === "preview") {
            $$renderer3.push("<!--[0-->");
            $$renderer3.push(`${escape_html(view().preview?.path ?? "No file selected")}`);
          } else {
            $$renderer3.push("<!--[-1-->");
            $$renderer3.push(`${escape_html("No file selected")}`);
          }
          $$renderer3.push(`<!--]--></div></div> <div class="flex shrink-0 items-center gap-1"><button type="button"${attr_class(clsx(toolBtn))} title="Close pane">`);
          Icon($$renderer3, { name: "close", size: 14 });
          $$renderer3.push(`<!----></button></div></div> <div class="min-h-0 flex-1 overflow-hidden">`);
          if (rightPaneMode === "preview") {
            $$renderer3.push("<!--[0-->");
            if (view().preview) {
              $$renderer3.push("<!--[0-->");
              $$renderer3.push(`<div class="flex h-full min-h-0 flex-col"><div class="min-h-0 flex-1 overflow-auto px-4 py-4">`);
              if (view().preview.content.length === 0) {
                $$renderer3.push("<!--[0-->");
                $$renderer3.push(`<div class="flex h-full items-center justify-center"><p class="text-sm text-faint">Empty file.</p></div>`);
              } else {
                $$renderer3.push("<!--[-1-->");
                $$renderer3.push(`<pre class="select-text whitespace-pre-wrap break-words font-mono text-xs leading-relaxed text-fg">${escape_html(view().preview.content)}</pre>`);
              }
              $$renderer3.push(`<!--]--></div></div>`);
            } else {
              $$renderer3.push("<!--[-1-->");
              $$renderer3.push(`<div class="flex h-full items-center justify-center p-10 text-center"><p class="text-sm text-muted">Select a file to preview.</p></div>`);
            }
            $$renderer3.push(`<!--]-->`);
          } else {
            $$renderer3.push("<!--[-1-->");
            {
              $$renderer3.push("<!--[-1-->");
              $$renderer3.push(`<div class="flex h-full items-center justify-center p-10 text-center"><p class="text-sm text-muted">Select a file to edit.</p></div>`);
            }
            $$renderer3.push(`<!--]-->`);
          }
          $$renderer3.push(`<!--]--></div></div>`);
        } else {
          $$renderer3.push("<!--[-1-->");
        }
        $$renderer3.push(`<!--]--></div> `);
        if (transfer()) {
          $$renderer3.push("<!--[0-->");
          $$renderer3.push(`<div class="shrink-0 border-t border-default px-4 py-2.5" aria-label="transfer progress"><div class="flex items-start justify-between gap-3"><div class="min-w-0 flex-1">`);
          if (transfer().preparing) {
            $$renderer3.push("<!--[0-->");
            $$renderer3.push(`<div class="truncate text-xs text-muted">${escape_html(transfer().kind === "delete" ? "Preparing delete…" : `Preparing ${transfer().kind}…`)}</div> <div class="truncate font-mono text-sm text-fg">${escape_html(transfer().name)}</div> `);
            if (transfer().currentFile) {
              $$renderer3.push("<!--[0-->");
              $$renderer3.push(`<div class="truncate text-xs text-muted">${escape_html(transfer().currentFile)}</div>`);
            } else {
              $$renderer3.push("<!--[-1-->");
            }
            $$renderer3.push(`<!--]-->`);
          } else {
            $$renderer3.push("<!--[-1-->");
            $$renderer3.push(`<div class="truncate text-xs text-muted">${escape_html(transfer().kind === "upload" ? "Uploading" : transfer().kind === "download" ? "Downloading" : "Deleting")} <span class="ml-1 font-mono text-fg">${escape_html(transfer().rootName ?? transfer().name)}</span></div> `);
            if (transfer().currentFile) {
              $$renderer3.push("<!--[0-->");
              $$renderer3.push(`<div class="truncate font-mono text-sm text-fg">${escape_html(transfer().currentFile)}</div>`);
            } else {
              $$renderer3.push("<!--[-1-->");
            }
            $$renderer3.push(`<!--]-->`);
          }
          $$renderer3.push(`<!--]--></div> <div class="shrink-0 text-right">`);
          if (transfer().preparing) {
            $$renderer3.push("<!--[0-->");
            $$renderer3.push(`<div class="text-xs text-muted">Scanning…</div>`);
          } else if (transfer().kind === "delete") {
            $$renderer3.push("<!--[1-->");
            $$renderer3.push(`<div class="text-xs tabular-nums text-muted">${escape_html(transfer().filesDone)} / ${escape_html(transfer().filesTotal)} items</div>`);
          } else {
            $$renderer3.push("<!--[-1-->");
            if (transfer().filesTotal > 0) {
              $$renderer3.push("<!--[0-->");
              $$renderer3.push(`<div class="text-xs tabular-nums text-muted">${escape_html(transfer().filesDone)} / ${escape_html(transfer().filesTotal)} files</div>`);
            } else {
              $$renderer3.push("<!--[-1-->");
            }
            $$renderer3.push(`<!--]--> <div class="text-xs tabular-nums text-muted">${escape_html(formatBytes(transfer().bytesDone))} / ${escape_html(formatBytes(transfer().bytesTotal))}</div>`);
          }
          $$renderer3.push(`<!--]--> `);
          if (transfer().transferId != null) {
            $$renderer3.push("<!--[0-->");
            $$renderer3.push(`<button class="mt-2 w-full rounded border border-red-500 px-2 py-1 text-xs text-red-500 hover:bg-red-500/10">Cancel this transfer</button>`);
          } else {
            $$renderer3.push("<!--[-1-->");
          }
          $$renderer3.push(`<!--]--> <button class="mt-1 w-full rounded border border-default px-2 py-1 text-xs text-muted hover:bg-surface-inset">Cancel all queued transfers</button></div></div> <div class="mt-2 h-1.5 overflow-hidden rounded-full bg-surface-inset"><div class="h-full rounded-full bg-accent transition-[width]"${attr_style(`width: ${stringify(transferPercent(transfer().bytesDone, transfer().bytesTotal))}%`)}></div></div></div>`);
        } else if (view().error) {
          $$renderer3.push("<!--[1-->");
          $$renderer3.push(`<div${attr_class(`shrink-0 border-t border-default px-4 py-2 text-xs ${view().error === CANCELLED ? "text-muted" : "text-status-crit"}`)}>${escape_html(store_get($$store_subs ??= {}, "$maskText", maskText)(view().error))}</div>`);
        } else {
          $$renderer3.push("<!--[-1-->");
        }
        $$renderer3.push(`<!--]--></div>`);
      }
      $$renderer3.push(`<!--]--></div> `);
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]--> `);
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]--> `);
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]--> `);
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]--> `);
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]--> `);
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]--> `);
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]--> `);
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]--> `);
      {
        $$renderer3.push("<!--[-1-->");
      }
      $$renderer3.push(`<!--]-->`);
    }
    do {
      $$settled = true;
      $$inner_renderer = $$renderer2.copy();
      $$render_inner($$inner_renderer);
    } while (!$$settled);
    $$renderer2.subsume($$inner_renderer);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function _page($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    const activeSessionId = derived$1(() => store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "session" ? store_get($$store_subs ??= {}, "$activeEntity", activeEntity).id : null);
    const selectorActive = derived$1(() => store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "dashboard" || store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "snippets" || store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "settings");
    AppShell($$renderer2, {
      children: ($$renderer3) => {
        $$renderer3.push(`<div class="relative h-full"><!--[-->`);
        const each_array = ensure_array_like(store_get($$store_subs ??= {}, "$sessions", sessions));
        for (let $$index = 0, $$length = each_array.length; $$index < $$length; $$index++) {
          let s = each_array[$$index];
          if (s.kind === "terminal") {
            $$renderer3.push("<!--[0-->");
            TerminalView($$renderer3, { active: activeSessionId() === s.id });
          } else {
            $$renderer3.push("<!--[-1-->");
            SftpView($$renderer3, { session: s, active: activeSessionId() === s.id });
          }
          $$renderer3.push(`<!--]-->`);
        }
        $$renderer3.push(`<!--]--> `);
        if (selectorActive()) {
          $$renderer3.push("<!--[0-->");
          $$renderer3.push(`<div class="absolute inset-0 pt-[var(--titlebar-h)]"><div class="h-full overflow-auto overscroll-contain">`);
          if (store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "dashboard") {
            $$renderer3.push("<!--[0-->");
            Dashboard($$renderer3);
          } else if (store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "snippets") {
            $$renderer3.push("<!--[1-->");
            Snippets($$renderer3);
          } else if (store_get($$store_subs ??= {}, "$activeEntity", activeEntity).kind === "settings") {
            $$renderer3.push("<!--[2-->");
            Settings($$renderer3);
          } else {
            $$renderer3.push("<!--[-1-->");
          }
          $$renderer3.push(`<!--]--></div></div>`);
        } else {
          $$renderer3.push("<!--[-1-->");
        }
        $$renderer3.push(`<!--]--></div>`);
      }
    });
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
export {
  _page as default
};
