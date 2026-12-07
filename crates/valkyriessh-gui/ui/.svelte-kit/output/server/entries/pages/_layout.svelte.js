import { e as escape_html, a4 as attr, a5 as store_get, a6 as unsubscribe_stores } from "../../chunks/index.js";
import { M as Modal, t as traySupport, i as isMac, q as quitPrompt } from "../../chunks/Modal.js";
import "@tauri-apps/api/core";
function QuitConfirm($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let { summary } = $$props;
    let dontAsk = false;
    let quitting = false;
    function cancel() {
      quitPrompt.set(null);
    }
    Modal($$renderer2, {
      label: "Quit ValkyrieSSH?",
      onClose: cancel,
      children: ($$renderer3) => {
        $$renderer3.push(`<div class="space-y-3 px-5 py-4"><h2 class="text-sm font-semibold">Quit ValkyrieSSH?</h2> <p class="text-sm text-muted">${escape_html(summary)} will be closed.</p> <label class="flex items-center gap-2 text-sm text-muted"><input type="checkbox" class="accent-accent"${attr("checked", dontAsk, true)}/> Don't ask again</label> `);
        if (store_get($$store_subs ??= {}, "$traySupport", traySupport).available) {
          $$renderer3.push("<!--[0-->");
          $$renderer3.push(`<button type="button" class="text-left text-sm text-fg underline underline-offset-2 hover:text-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus">${escape_html(isMac ? "Keep running in the menu bar instead" : "Keep running in the tray instead")}</button>`);
        } else {
          $$renderer3.push("<!--[-1-->");
        }
        $$renderer3.push(`<!--]--> <div class="flex justify-end gap-2 pt-1"><button type="button" class="inline-flex items-center justify-center rounded-full px-7 py-2.5 text-sm font-medium transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus disabled:opacity-50 text-muted hover:bg-surface-inset hover:text-fg">Cancel</button> <button type="button" class="inline-flex items-center justify-center rounded-full px-7 py-2.5 text-sm font-medium transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus disabled:opacity-50 bg-status-crit text-bg hover:opacity-90 active:scale-[0.98]"${attr("disabled", quitting, true)}>Quit</button></div></div>`);
      }
    });
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
function _layout($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let { children } = $$props;
    children($$renderer2);
    $$renderer2.push(`<!----> `);
    if (store_get($$store_subs ??= {}, "$quitPrompt", quitPrompt) !== null) {
      $$renderer2.push("<!--[0-->");
      QuitConfirm($$renderer2, {
        summary: store_get($$store_subs ??= {}, "$quitPrompt", quitPrompt)
      });
    } else {
      $$renderer2.push("<!--[-1-->");
    }
    $$renderer2.push(`<!--]-->`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
export {
  _layout as default
};
