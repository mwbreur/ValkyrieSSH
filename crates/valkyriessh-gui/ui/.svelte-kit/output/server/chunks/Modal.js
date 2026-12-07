import { invoke } from "@tauri-apps/api/core";
import * as TAURI_API_EVENT from "@tauri-apps/api/event";
import "@tauri-apps/api/webviewWindow";
import { w as writable, d as derived } from "./index2.js";
import { ae as ssr_context, a8 as attr_style, aa as stringify, a4 as attr, a6 as unsubscribe_stores, a3 as derived$1, a5 as store_get } from "./index.js";
import "clsx";
function onDestroy(fn) {
  /** @type {SSRContext} */
  ssr_context.r.on_destroy(fn);
}
const commands = {
  /**
   * Return the cached host list (populated at startup / on reload, tech-gui.md §4.2).
   */
  async listHosts() {
    try {
      return { status: "ok", data: await invoke("list_hosts") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Reload hosts from the shared config, refresh the cache, restart the pollers,
   * bring running tunnels in line with the edit, and broadcast the new list via
   * `hosts-loaded` followed by every live tunnel's status (tech-gui.md §4.2). Also
   * the startup entry point: the frontend calls it once its event bridge is up,
   * which is when tunnels autostart.
   */
  async reloadHosts() {
    try {
      return { status: "ok", data: await invoke("reload_hosts") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Add or edit a host and persist to `hosts.toml` (tech-gui.md §4.2, Stage 4.1).
   * Upserts by name. Editing an SSH-config import adopts it: the saved copy is a manual
   * entry that `merge_hosts` then prefers over the parsed one, so `~/.ssh/config` itself
   * is still never written. The frontend calls `reload_hosts` afterwards to refresh the
   * merged cache + restart the pollers. Secrets stay backend-side (§3.4): the payload's
   * password/identity never left the backend.
   */
  async saveHost(input) {
    try {
      return { status: "ok", data: await invoke("save_host", { input }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Delete a manual host by name and persist (tech-gui.md §4.2, Stage 4.1). Only manual
   * entries live in `hosts.toml`, so an SSH-config name — or a missing one — is a no-op
   * success: the desired end state (absent) already holds.
   */
  async deleteHost(name) {
    try {
      return { status: "ok", data: await invoke("delete_host", { name }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * List saved snippets from the shared `snippets.toml` (tech-gui.md §4.2).
   */
  async listSnippets() {
    try {
      return { status: "ok", data: await invoke("list_snippets") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Upsert a snippet by name and persist the whole list (tech-gui.md §4.2). A new
   * name appends; an existing name is replaced in place (an in-place edit). A rename
   * is a frontend delete-old + save-new, since the contract keys snippets on `name`.
   */
  async saveSnippet(snippet) {
    try {
      return { status: "ok", data: await invoke("save_snippet", { snippet }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Delete the snippet named `name` and persist (tech-gui.md §4.2). A missing name is
   * a no-op success — the desired end state (absent) already holds.
   */
  async deleteSnippet(name) {
    try {
      return { status: "ok", data: await invoke("delete_snippet", { name }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Execute a snippet on one or more hosts (tech-gui.md §4.2). Substitutes the
   * provided values into declared placeholders, then fires one task per host that
   * runs the command over a fresh SSH session and emits a `snippet-result` (§4.3).
   * Fire-and-forget: results arrive as events, mirroring the core's own model.
   */
  async executeSnippet(snippetName, hostNames, params) {
    try {
      return { status: "ok", data: await invoke("execute_snippet", { snippetName, hostNames, params }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Open a terminal for `host_name`, streaming raw output into `on_output`. Returns
   * the public session id used by the write/resize/close commands (tech-gui.md §4.2).
   */
  async terminalOpen(hostName, cols, rows, onOutput) {
    try {
      return { status: "ok", data: await invoke("terminal_open", { hostName, cols, rows, onOutput }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Send keystrokes / pasted bytes to a terminal (tech-gui.md §4.2). Input is
   * low-volume, so the ordinary `number[]` path is fine here (only output is raw).
   */
  async terminalWrite(sessionId, data) {
    try {
      return { status: "ok", data: await invoke("terminal_write", { sessionId, data }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Reflow a terminal to `cols` x `rows` (tech-gui.md §4.2).
   */
  async terminalResize(sessionId, cols, rows) {
    try {
      return { status: "ok", data: await invoke("terminal_resize", { sessionId, cols, rows }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Close a terminal and its connection (tech-gui.md §4.2). The frontend has already
   * dropped the tab, so the resulting `PtyExited` emits no `terminal-exited` (§3.4).
   */
  async terminalClose(sessionId) {
    try {
      return { status: "ok", data: await invoke("terminal_close", { sessionId }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Paste into the focused terminal the way the webview's own Ctrl+Shift+V does.
   * WebKitGTK binds that chord by its key symbol, so under a non-Latin layout it never
   * fires and the frontend asks here instead. The other webviews bind it by the
   * physical key and never need this.
   */
  async terminalPaste() {
    try {
      return { status: "ok", data: await invoke("terminal_paste") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Write `text` to the host clipboard. Used for OSC 52 clipboard sequences emitted by
   * remote terminal apps (e.g. TUI copy actions over SSH), which arrive asynchronously
   * outside any webview user gesture where `navigator.clipboard.writeText` may be denied.
   */
  async terminalCopy(text) {
    try {
      return { status: "ok", data: await invoke("terminal_copy", { text }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Read the system clipboard as text.
   */
  async clipboardReadText() {
    try {
      return { status: "ok", data: await invoke("clipboard_read_text") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Put `text` on the system clipboard.
   */
  async clipboardWriteText(text) {
    try {
      return { status: "ok", data: await invoke("clipboard_write_text", { text }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Open an SFTP session for `host_name` (tech-gui.md §4.2). Awaits the core connect,
   * registers the manager under a fresh public id, and spawns the per-session
   * forwarder; the `sftp-connected` ack then arrives stamped with that id (§3.4).
   */
  async sftpOpen(hostName) {
    try {
      return { status: "ok", data: await invoke("sftp_open", { hostName }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * List a remote directory (tech-gui.md §4.2); the result arrives as `sftp-dir-listed`.
   */
  async sftpList(sessionId, path) {
    try {
      return { status: "ok", data: await invoke("sftp_list", { sessionId, path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Upload a local file or folder to a remote path (tech-gui.md §4.2). Allocates a
   * transfer id owned by this session so `transfer-progress` routes back to the tab
   * (§3.4).
   */
  async sftpUpload(sessionId, local, remote) {
    try {
      return { status: "ok", data: await invoke("sftp_upload", { sessionId, local, remote }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Download a remote file or folder to a local path (tech-gui.md §4.2). See
   * `sftp_upload` for the transfer-id routing. `local` ends in the name the server
   * listed, which the frontend checks is one plain name; the core keeps every name in
   * a folder inside the destination (§3.2).
   */
  async sftpDownload(sessionId, local, remote) {
    try {
      return { status: "ok", data: await invoke("sftp_download", { sessionId, local, remote }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Cancel the transfer this session is running (tech-gui.md §4.2). It stops at its
   * next step, and its `sftp-op-done` says it was cancelled.
   */
  async sftpCancel(sessionId) {
    try {
      return { status: "ok", data: await invoke("sftp_cancel", { sessionId }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Cancel a file/dir transfer
   */
  async sftpCancelTransfer(sessionId, transferId) {
    try {
      return { status: "ok", data: await invoke("sftp_cancel_transfer", { sessionId, transferId }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  async sftpUploadDir(sessionId, local, remote) {
    try {
      return { status: "ok", data: await invoke("sftp_upload_dir", { sessionId, local, remote }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  async sftpDownloadDir(sessionId, remote, local) {
    try {
      return { status: "ok", data: await invoke("sftp_download_dir", { sessionId, remote, local }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Create a remote directory (tech-gui.md §4.2); completion arrives as `sftp-op-done`.
   */
  async sftpMkdir(sessionId, path) {
    try {
      return { status: "ok", data: await invoke("sftp_mkdir", { sessionId, path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Rename / move a remote path (tech-gui.md §4.2).
   */
  async sftpRename(sessionId, from, to) {
    try {
      return { status: "ok", data: await invoke("sftp_rename", { sessionId, from, to }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Delete a remote file or directory. Allocates a transfer id so the normal
   * transfer-progress channel can also report delete progress to the owning tab.
   */
  async sftpDelete(sessionId, path) {
    try {
      return { status: "ok", data: await invoke("sftp_delete", { sessionId, path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Read a remote file's preview bytes (tech-gui.md §4.2); arrives as `file-preview`.
   */
  async sftpPreview(sessionId, path) {
    try {
      return { status: "ok", data: await invoke("sftp_preview", { sessionId, path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Read a complete remote file for the in-app editor. The core enforces the
   * 64 MiB editor cap and UTF-8 validation; the result arrives as `file-content-ready`.
   */
  async sftpReadFile(sessionId, path) {
    try {
      return { status: "ok", data: await invoke("sftp_read_file", { sessionId, path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Write the in-app editor buffer back to the remote file.
   */
  async sftpWriteFile(sessionId, path, content) {
    try {
      return { status: "ok", data: await invoke("sftp_write_file", { sessionId, path, content }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Create a unique local temporary path for a large-file external edit. The empty
   * file is created with `create_new` so a collision cannot overwrite an existing file.
   */
  async sftpPrepareExternalEdit(remotePath) {
    try {
      return { status: "ok", data: await invoke("sftp_prepare_external_edit", { remotePath }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Hash a local edit file for change detection without sending its contents through IPC.
   */
  async sftpLocalFileHash(path) {
    try {
      return { status: "ok", data: await invoke("sftp_local_file_hash", { path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Run the user's configured external editor and wait for it to exit.
   * GUI editors are launched directly in blocking mode, while terminal editors
   * are opened inside the platform's terminal application.
   */
  async sftpOpenExternalEditor(path, editor) {
    try {
      return { status: "ok", data: await invoke("sftp_open_external_editor", { path, editor }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Remove an external-editor temporary file. Cleanup is idempotent.
   */
  async sftpRemoveTempFile(path) {
    try {
      return { status: "ok", data: await invoke("sftp_remove_temp_file", { path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Close an SFTP session and its connection, stopping its transfer (tech-gui.md §4.2).
   */
  async sftpClose(sessionId) {
    try {
      return { status: "ok", data: await invoke("sftp_close", { sessionId }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * List a local directory (tech-gui.md §4.2). Returns directly off the async worker;
   * the GUI never emits `LocalDirListed` (§4.3). The core prepends a `..` entry and
   * sorts dirs-first.
   */
  async listLocalDir(path) {
    try {
      return { status: "ok", data: await invoke("list_local_dir", { path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * The roots the local pane can switch to: every drive letter on Windows, `/`
   * elsewhere (tech-gui.md §4.2).
   */
  async listLocalRoots() {
    return await invoke("list_local_roots");
  },
  /**
   * Delete exactly one local filesystem entry. Directories are removed only when
   * already empty; the SFTP view enumerates directory contents and deletes entries
   * one-by-one so cancellation can happen between entries.
   */
  async localDelete(path) {
    try {
      return { status: "ok", data: await invoke("local_delete", { path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Create a local directory (tech-gui.md §4.2). Mirrors `sftp_mkdir` for the
   * local filesystem so both panes expose the same toolbar actions.
   */
  async localMkdir(path) {
    try {
      return { status: "ok", data: await invoke("local_mkdir", { path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Read a complete local UTF-8 text file for the in-app editor (tech-gui.md §4.2).
   * Mirrors `sftp_read_file` so the editor can switch backends transparently.
   */
  async localReadFile(path) {
    try {
      return { status: "ok", data: await invoke("local_read_file", { path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Rename or move a local file or directory (tech-gui.md §4.2). Mirrors
   * `sftp_rename` and preserves the unified local/remote workflow.
   */
  async localRename(from, to) {
    try {
      return { status: "ok", data: await invoke("local_rename", { from, to }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Overwrite a local file with the editor buffer (tech-gui.md §4.2). Mirrors
   * `sftp_write_file` and keeps the editor backend-agnostic.
   */
  async localWriteFile(path, content) {
    try {
      return { status: "ok", data: await invoke("local_write_file", { path, content }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Read up to 4 KiB of a local file as UTF-8 for preview (tech-gui.md §4.2).
   */
  async previewLocalFile(path) {
    try {
      return { status: "ok", data: await invoke("preview_local_file", { path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Prepares external editors for local files
   */
  async localPrepareExternalEdit(path) {
    try {
      return { status: "ok", data: await invoke("local_prepare_external_edit", { path }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Start auto key-setup for `host_name` (tech-gui.md §4.2). Fire-and-forget: the flow
   * runs on a background task and reports via `key-setup-*` events, mirroring the core's
   * own model. Resolving the full host record (secrets included) stays backend-side
   * (§3.4). One run at a time: an unknown host or a run already in flight is the
   * synchronous error, so two runs never race a `hosts.toml` write.
   */
  async startKeySetup(hostName) {
    try {
      return { status: "ok", data: await invoke("start_key_setup", { hostName }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Start `hostName`'s tunnel, or restart it if one is running. Async because the
   * tunnel is spawned onto the Tauri runtime.
   */
  async tunnelStart(hostName) {
    try {
      return { status: "ok", data: await invoke("tunnel_start", { hostName }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Stop `hostName`'s tunnel. A no-op when none runs.
   */
  async tunnelStop(hostName) {
    try {
      return { status: "ok", data: await invoke("tunnel_stop", { hostName }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Trigger an immediate metric poll of every host (tech-gui.md §4.2). Used by the
   * settings-driven refresh cadence (§4.3); a no-op before the pollers start.
   */
  async refreshMetrics() {
    try {
      return { status: "ok", data: await invoke("refresh_metrics") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Decrypt `key_path` with `passphrase` and remember it for this process. Only a
   * key the core reported in `key-passphrase-required` is accepted; connections
   * waiting on it retry at once.
   */
  async unlockIdentity(keyPath, passphrase) {
    try {
      return { status: "ok", data: await invoke("unlock_identity", { keyPath, passphrase }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Answer the `password-required` prompt `request_id`: a password to try, or
   * `null` to cancel that login. The connection checks it with the server and
   * asks again if it is refused.
   */
  async answerPassword(requestId, password) {
    try {
      return { status: "ok", data: await invoke("answer_password", { requestId, password }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Minimize and close to the tray, or not. Resolves to what this desktop allows —
   * a tray at all, and minimizing into it; what it does not, the window keeps doing
   * as before.
   */
  async setTrayBehavior(minimizeToTray, closeToTray) {
    try {
      return { status: "ok", data: await invoke("set_tray_behavior", { minimizeToTray, closeToTray }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Query GitHub for a newer release (tech-gui.md §4.2). `None` means up to date — the
   * core swallows network/parse errors so a failed check never disrupts.
   */
  async checkUpdate() {
    try {
      return { status: "ok", data: await invoke("check_update") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Download and install the latest desktop bundle via `tauri-plugin-updater` (tech-gui.md
   * §4.3/§3.7). Until Stage 5 configures the updater endpoints + signing key the plugin
   * has nothing to point at, so this reports "not available yet" rather than touching the
   * running binary.
   */
  async installUpdate() {
    try {
      return { status: "ok", data: await invoke("install_update") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Read the update-checker preferences from the shared config (tech-gui.md §4.3).
   */
  async loadUpdateConfig() {
    try {
      return { status: "ok", data: await invoke("load_update_config") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Persist the update-checker preferences to the shared config's `[update]` section
   * (tech-gui.md §4.3). Writes off the async worker — parse + atomic write are blocking.
   */
  async saveUpdateConfig(config) {
    try {
      return { status: "ok", data: await invoke("save_update_config", { config }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Read the shared `[general]` configuration.
   */
  async loadGeneralConfig() {
    try {
      return { status: "ok", data: await invoke("load_general_config") };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  },
  /**
   * Persist the shared `[general]` configuration.
   */
  async saveGeneralConfig(config) {
    try {
      return { status: "ok", data: await invoke("save_general_config", { config }) };
    } catch (e) {
      if (e instanceof Error) throw e;
      else return { status: "error", error: e };
    }
  }
};
__makeEvents__({
  error: "error",
  fileContentReadFailed: "file-content-read-failed",
  fileContentReady: "file-content-ready",
  filePreview: "file-preview",
  fileWriteDone: "file-write-done",
  hostStatusChanged: "host-status-changed",
  hostsLoaded: "hosts-loaded",
  keyPassphraseRequired: "key-passphrase-required",
  keySetupComplete: "key-setup-complete",
  keySetupFailed: "key-setup-failed",
  keySetupProgress: "key-setup-progress",
  keySetupRollback: "key-setup-rollback",
  metricsUpdated: "metrics-updated",
  passwordRequired: "password-required",
  servicesDetected: "services-detected",
  servicesFailed: "services-failed",
  sftpConnected: "sftp-connected",
  sftpDirListed: "sftp-dir-listed",
  sftpDisconnected: "sftp-disconnected",
  sftpOpDone: "sftp-op-done",
  snippetResult: "snippet-result",
  terminalExited: "terminal-exited",
  transferProgress: "transfer-progress",
  tunnelStatusChanged: "tunnel-status-changed",
  updateAvailable: "update-available"
});
function __makeEvents__(mappings) {
  return new Proxy(
    {},
    {
      get: (_, event) => {
        const name = mappings[event];
        return new Proxy(() => {
        }, {
          apply: (_2, __, [window]) => ({
            listen: (arg) => window.listen(name, arg),
            once: (arg) => window.once(name, arg),
            emit: (arg) => window.emit(name, arg)
          }),
          get: (_2, command) => {
            switch (command) {
              case "listen":
                return (arg) => TAURI_API_EVENT.listen(name, arg);
              case "once":
                return (arg) => TAURI_API_EVENT.once(name, arg);
              case "emit":
                return (arg) => TAURI_API_EVENT.emit(name, arg);
            }
          }
        });
      }
    }
  );
}
const hosts = writable([]);
function firstOfEachName(list) {
  const seen = /* @__PURE__ */ new Set();
  return list.filter((h) => {
    if (seen.has(h.name)) return false;
    seen.add(h.name);
    return true;
  });
}
const sessionStatusDot = {
  connecting: "unknown",
  connected: "ok",
  failed: "crit",
  closed: "off",
  unknown: "unknown"
};
function sessionLabel(s) {
  return s.hostName;
}
function sessionTitle(s) {
  return `${s.hostName} · ${s.kind}`;
}
function createSessions() {
  const { subscribe, update } = writable([]);
  let nextId = 1;
  return {
    subscribe,
    spawn(kind, hostName) {
      const session = { id: nextId++, kind, hostName, status: "connecting" };
      update((list) => [...list, session]);
      return session;
    },
    /** Record the backend public id once `terminal_open` resolves (tech-gui.md §3.4). */
    setTermId(id, termId) {
      update((list) => list.map((s) => s.id === id ? { ...s, termId } : s));
    },
    /** Update a session's connection state (drives its status dot). */
    setStatus(id, status) {
      update((list) => list.map((s) => s.id === id ? { ...s, status } : s));
    },
    close(id) {
      update((list) => list.filter((s) => s.id !== id));
    }
  };
}
const sessions = createSessions();
const CANCELLED = "Transfer cancelled";
function emptyPane() {
  return { path: "", entries: [], loading: true, marked: /* @__PURE__ */ new Set() };
}
function newSession(hostName) {
  return {
    hostName,
    status: "connecting",
    local: emptyPane(),
    remote: emptyPane(),
    pending: []
  };
}
function applyListing(pane, path, entries) {
  return {
    ...pane,
    path,
    entries,
    loading: false,
    marked: /* @__PURE__ */ new Set(),
    error: void 0
  };
}
function toggleMark(pane, path) {
  const marked = new Set(pane.marked);
  if (marked.has(path)) marked.delete(path);
  else marked.add(path);
  return { ...pane, marked };
}
function markedEntries(pane) {
  return pane.entries.filter((e) => pane.marked.has(e.path));
}
function rootOf(path, roots) {
  const lower = path.toLowerCase();
  return roots.find((root) => lower.startsWith(root.toLowerCase())) ?? "";
}
function formatBytes(bytes) {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(value < 10 ? 1 : 0)} ${units[unit]}`;
}
const dateFormat = new Intl.DateTimeFormat(void 0, {
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit"
});
const dateFormatFull = new Intl.DateTimeFormat(void 0, {
  dateStyle: "full",
  timeStyle: "medium"
});
function formatDate(secs, full = false) {
  if (secs == null || !Number.isFinite(secs)) return "—";
  const date = new Date(secs * 1e3);
  if (Number.isNaN(date.getTime())) return "—";
  return (full ? dateFormatFull : dateFormat).format(date);
}
function mergeRefresh(current, next) {
  if (!current || current === next) return next;
  return "both";
}
function applyProgress(session, p) {
  const front = session.pending[0];
  if (!front || front.kind !== "upload" && front.kind !== "download" && front.kind !== "delete") {
    return session;
  }
  return {
    ...session,
    transfer: {
      transferId: p.transferId,
      stage: p.stage,
      kind: front.kind,
      rootName: p.rootName,
      currentFile: p.currentFile,
      bytesDone: p.bytesDone,
      bytesTotal: p.bytesTotal,
      filesDone: p.filesDone,
      filesTotal: p.filesTotal
    }
  };
}
function transferState(session) {
  if (session.transfer) {
    const t = session.transfer;
    return {
      ...t,
      name: t.rootName || t.currentFile || "",
      done: t.bytesDone,
      total: t.bytesTotal,
      preparing: false
    };
  }
  const front = session.pending[0];
  if (front?.kind !== "upload" && front?.kind !== "download") return void 0;
  return {
    stage: "preparing",
    kind: front.kind,
    name: front.name ?? "",
    rootName: front.name ?? "",
    currentFile: "",
    done: 0,
    total: 0,
    bytesDone: 0,
    bytesTotal: 0,
    filesDone: 0,
    filesTotal: 0,
    preparing: true
  };
}
function applyOpDone(session, ok, error) {
  if (session.pending.length === 0) return session;
  const [front, ...rest] = session.pending;
  const wasTransfer = front.kind === "upload" || front.kind === "download" || front.kind === "delete";
  const keep = ok || error === CANCELLED && session.error != null;
  const displayError = !ok && front.kind === "delete" && /transfer\s+cancelled/i.test(error ?? "") ? "Delete canceled" : keep ? session.error : error ?? "Operation failed";
  return {
    ...session,
    pending: rest,
    refresh: mergeRefresh(session.refresh, front.refresh),
    error: displayError,
    transfer: wasTransfer ? void 0 : session.transfer
  };
}
function createSftp() {
  const { subscribe, update } = writable(/* @__PURE__ */ new Map());
  function mut(id, fn) {
    update((m) => {
      const session = m.get(id);
      if (!session) return m;
      const next = new Map(m);
      next.set(id, fn(session));
      return next;
    });
  }
  return {
    subscribe,
    /** Register a freshly opened session (called once `sftp_open` resolves). */
    open(id, hostName) {
      update((m) => new Map(m).set(id, newSession(hostName)));
    },
    setStatus(id, status) {
      mut(id, (s) => ({ ...s, status }));
    },
    /** Mark a pane as loading before a listing request goes out. */
    beginLoading(id, side) {
      mut(id, (s) => ({ ...s, [side]: { ...s[side], loading: true } }));
    },
    listing(id, side, path, entries) {
      mut(id, (s) => ({ ...s, [side]: applyListing(s[side], path, entries) }));
    },
    paneError(id, side, error) {
      mut(id, (s) => ({ ...s, [side]: { ...s[side], loading: false, error } }));
    },
    toggleMark(id, side, path) {
      mut(id, (s) => ({ ...s, [side]: toggleMark(s[side], path) }));
    },
    pushOp(id, op) {
      mut(id, (s) => ({ ...s, pending: [...s.pending, op] }));
    },
    progress(id, p) {
      mut(id, (s) => applyProgress(s, p));
    },
    opDone(id, ok, error) {
      mut(id, (s) => applyOpDone(s, ok, error));
    },
    setPreview(id, preview) {
      mut(id, (s) => ({ ...s, preview }));
    },
    clearPreview(id) {
      mut(id, (s) => ({ ...s, preview: void 0 }));
    },
    clearRefresh(id) {
      mut(id, (s) => ({ ...s, refresh: void 0 }));
    },
    /** Drop the surfaced op error — called when a new batch is enqueued, so a fresh
     *  action starts clean while a finished batch's error still lingered until now. */
    clearError(id) {
      mut(id, (s) => ({ ...s, error: void 0 }));
    },
    /** A soft error (e.g. a failed listing reported as `sftp-disconnected`, §4.3). The
     *  core emits it only for a remote `ListDir`, so clear just the remote pane's loading
     *  (leaving it set strands it on "Loading…"); a legit in-flight local listing keeps
     *  its own spinner. */
    sessionError(id, error) {
      mut(id, (s) => ({
        ...s,
        error,
        remote: { ...s.remote, loading: false }
      }));
    },
    remove(id) {
      update((m) => {
        if (!m.has(id)) return m;
        const next = new Map(m);
        next.delete(id);
        return next;
      });
    }
  };
}
createSftp();
function createActiveEntity() {
  const { subscribe, set } = writable({ kind: "dashboard" });
  return {
    subscribe,
    selectDashboard: () => set({ kind: "dashboard" }),
    selectSnippets: () => set({ kind: "snippets" }),
    selectSettings: () => set({ kind: "settings" }),
    activateSession: (id) => set({ kind: "session", id })
  };
}
const activeEntity = createActiveEntity();
const ERROR_TTL_MS = 8e3;
const NOTIFICATION_TIMEOUT_OPTIONS = [4e3, 8e3, 15e3, 0];
const LOCAL_KEY$9 = "valkyriessh-notification-timeout";
const STORE_FILE$9 = "settings.json";
const STORE_KEY$9 = "notificationTimeoutMs";
function parseTimeout(raw) {
  return NOTIFICATION_TIMEOUT_OPTIONS.find((v) => v === raw) ?? ERROR_TTL_MS;
}
function mirroredTimeout() {
  try {
    const raw = localStorage.getItem(LOCAL_KEY$9);
    return raw != null ? parseTimeout(Number(raw)) : ERROR_TTL_MS;
  } catch {
    return ERROR_TTL_MS;
  }
}
function createNotificationTimeout() {
  let current = mirroredTimeout();
  const { subscribe, set: setStore } = writable(current);
  let interacted = false;
  function apply(ms, user) {
    current = ms;
    setStore(ms);
    try {
      localStorage.setItem(LOCAL_KEY$9, String(ms));
    } catch {
    }
    if (user) {
      interacted = true;
      void (async () => {
        try {
          const { load } = await import("@tauri-apps/plugin-store");
          const store = await load(STORE_FILE$9);
          await store.set(STORE_KEY$9, ms);
          await store.save();
        } catch {
        }
      })();
    }
  }
  return {
    subscribe,
    get: () => current,
    set: (ms) => apply(parseTimeout(ms), true),
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE$9);
        const saved = await store.get(STORE_KEY$9);
        if (!interacted && saved !== void 0 && saved !== null) {
          apply(parseTimeout(saved), false);
        }
      } catch {
      }
    }
  };
}
const notificationTimeout = createNotificationTimeout();
function createLastError() {
  const { subscribe, set } = writable(null);
  let timer;
  return {
    subscribe,
    set(message) {
      if (timer !== void 0) clearTimeout(timer);
      timer = void 0;
      set(message);
      const ttl = notificationTimeout.get();
      if (message && ttl > 0) {
        timer = setTimeout(() => {
          timer = void 0;
          set(null);
        }, ttl);
        timer.unref?.();
      }
    }
  };
}
const lastError = createLastError();
const passphraseQueue = writable([]);
const passphrasePrompt = derived(passphraseQueue, (queue) => queue[0] ?? null);
function settlePassphrase(keyPath) {
  passphraseQueue.update((queue) => queue.filter((p) => p.keyPath !== keyPath));
}
const LOCAL_KEY$8 = "valkyriessh-streamer-mode";
const STORE_FILE$8 = "settings.json";
const STORE_KEY$8 = "streamerMode";
function mirrored$4() {
  try {
    return localStorage.getItem(LOCAL_KEY$8) === "true";
  } catch {
    return false;
  }
}
function mirrorLocal$8(on) {
  try {
    localStorage.setItem(LOCAL_KEY$8, String(on));
  } catch {
  }
}
async function persistStore$8(on) {
  try {
    const { load } = await import("@tauri-apps/plugin-store");
    const store = await load(STORE_FILE$8);
    await store.set(STORE_KEY$8, on);
    await store.save();
  } catch {
  }
}
function createStreamerMode() {
  const initial = mirrored$4();
  const { subscribe, set: setStore } = writable(initial);
  let current = initial;
  let interacted = false;
  function apply(on, user) {
    current = on;
    setStore(on);
    mirrorLocal$8(on);
    if (user) {
      interacted = true;
      void persistStore$8(on);
    }
  }
  return {
    subscribe,
    set: (on) => apply(on, true),
    toggle: () => apply(!current, true),
    /** Reconcile with the canonical tauri-plugin-store value once Tauri is reachable. */
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE$8);
        const saved = await store.get(STORE_KEY$8);
        if (!interacted && typeof saved === "boolean") apply(saved, false);
      } catch {
      }
    }
  };
}
const streamerMode = createStreamerMode();
function hash(seed, salt) {
  let h = (2166136261 ^ salt) >>> 0;
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}
const PUBLIC_FIRST_OCTET = [
  23,
  45,
  51,
  62,
  72,
  84,
  91,
  103,
  116,
  128,
  139,
  146,
  151,
  167,
  178,
  185,
  193,
  201,
  209,
  217
];
const DOMAIN_WORDS = [
  "nova",
  "atlas",
  "harbor",
  "quartz",
  "vertex",
  "cobalt",
  "summit",
  "delta",
  "onyx",
  "cedar",
  "orbit",
  "flux",
  "ridge",
  "pixel",
  "crimson",
  "zephyr"
];
function isIpv4(host) {
  const parts = host.split(".");
  return parts.length === 4 && parts.every((p) => /^\d{1,3}$/.test(p) && Number(p) <= 255);
}
function fakeIpv4(host) {
  const first = PUBLIC_FIRST_OCTET[hash(host, 1) % PUBLIC_FIRST_OCTET.length];
  const b = hash(host, 2) % 256;
  const c = hash(host, 3) % 256;
  const d = 1 + hash(host, 4) % 254;
  return `${first}.${b}.${c}.${d}`;
}
function fakeIpv6(host) {
  const g = (salt) => (hash(host, salt) & 65535).toString(16).padStart(4, "0");
  return `2a02:${g(1)}:${g(2)}::${g(3)}`;
}
function fakeDomain(host) {
  const labels = host.split(".");
  const tld = labels.length > 1 ? labels[labels.length - 1] : "net";
  const word = DOMAIN_WORDS[hash(host, 5) % DOMAIN_WORDS.length];
  const n = hash(host, 6) % 100;
  return `${word}${n}.${tld}`;
}
function maskHostname(hostname) {
  const h = hostname.trim();
  if (!h) return hostname;
  if (isIpv4(h)) return fakeIpv4(h);
  if (h.includes(":")) return fakeIpv6(h);
  return fakeDomain(h);
}
function displayHostname(hostname, streamerOn) {
  return streamerOn ? maskHostname(hostname) : hostname;
}
const REVEALS_NOTHING = /^(localhost|127(\.\d{1,3}){3}|::1|\*|0\.0\.0\.0|::)$/i;
function maskAddress(address) {
  return REVEALS_NOTHING.test(address.trim()) ? address : maskHostname(address);
}
const singleLabel = (address) => !/[.:]/.test(address);
function knownAddresses(list) {
  const seen = /* @__PURE__ */ new Set();
  for (const h of list) {
    const ends = h.localForwards.flatMap((f) => [f.remoteHost, f.bindAddress ?? ""]);
    for (const raw of [h.hostname, ...ends]) {
      const a = raw.trim();
      if (a && !REVEALS_NOTHING.test(a)) seen.add(a);
    }
  }
  return [...seen].sort((a, b) => b.length - a.length);
}
const OCTET = String.raw`(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)`;
const IPV4 = String.raw`${OCTET}(?:\.${OCTET}){3}`;
const HEX = "[0-9a-fA-F]{1,4}";
const HEXES = `${HEX}(?::${HEX}){0,6}`;
const IPV6 = `(?:${HEX}:){6}${IPV4}|(?:${HEXES})?::(?:${HEX}:){0,5}${IPV4}|(?:${HEX}:){7}${HEX}|(?:${HEXES})?::(?:${HEXES})?`;
const START = String.raw`(^|[^\w.+/\\-])`;
const END = String.raw`(?=$|[^\w.+-]|\.(?!\w))`;
const DOMAIN = String.raw`[a-zA-Z0-9-]+(?:\.[a-zA-Z0-9-]+)+`;
const HOP = `ProxyJump (?:via|hop|cycle detected at) '|connecting via '|open tunnel to `;
const escapeRegExp = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const caseless = (s) => s.replace(/[a-z]/gi, (c) => `[${c.toLowerCase()}${c.toUpperCase()}]`);
function addressMasker(known) {
  const exact = new Set(known);
  const firstSeen = /* @__PURE__ */ new Map();
  for (const k of known) if (!singleLabel(k) && !firstSeen.has(k.toLowerCase())) firstSeen.set(k.toLowerCase(), k);
  const names = known.filter((k) => singleLabel(k) || firstSeen.get(k.toLowerCase()) === k).map((k) => singleLabel(k) ? escapeRegExp(k) : caseless(escapeRegExp(k)));
  const token = [...names, IPV4, IPV6].join("|");
  const re = new RegExp(`${START}(${token})${END}|(${HOP})(${token}|${DOMAIN})${END}|@(${DOMAIN})${END}`, "g");
  const disguise = (a) => maskAddress(exact.has(a) ? a : firstSeen.get(a.toLowerCase()) ?? a);
  return (text) => text.replace(re, (_, pre, address, hop, hopAddress, domain) => {
    if (address !== void 0) return `${pre}${disguise(address)}`;
    if (hopAddress !== void 0) return `${hop}${disguise(hopAddress)}`;
    return `@${maskAddress(domain ?? "")}`;
  });
}
const maskText = derived(
  [streamerMode, hosts],
  ([on, list]) => on ? addressMasker(knownAddresses(list)) : (text) => text
);
const passwordQueue = writable([]);
const passwordPrompt = derived(passwordQueue, (queue) => queue[0] ?? null);
function settlePassword(requestId) {
  passwordQueue.update((queue) => queue.filter((p) => p.requestId !== requestId));
}
function displayLogin(login, streamerOn) {
  const at = login.lastIndexOf("@");
  return `${login.slice(0, at + 1)}${displayHostname(login.slice(at + 1), streamerOn)}`;
}
const LOCAL_KEY$7 = "valkyriessh-theme";
const STORE_FILE$7 = "settings.json";
const STORE_KEY$7 = "theme";
function paintedTheme() {
  if (typeof document !== "undefined") {
    const attr2 = document.documentElement.getAttribute("data-theme");
    if (attr2 === "light" || attr2 === "dark") return attr2;
  }
  return "dark";
}
function reflectAttribute(theme2) {
  if (typeof document !== "undefined") {
    document.documentElement.setAttribute("data-theme", theme2);
  }
}
function mirrorLocal$7(theme2) {
  try {
    localStorage.setItem(LOCAL_KEY$7, theme2);
  } catch {
  }
}
async function persistStore$7(theme2) {
  try {
    const { load } = await import("@tauri-apps/plugin-store");
    const store = await load(STORE_FILE$7);
    await store.set(STORE_KEY$7, theme2);
    await store.save();
  } catch {
  }
}
async function syncNativeWindow(theme2) {
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().setTheme(theme2);
  } catch {
  }
}
function createTheme() {
  const painted = paintedTheme();
  const { subscribe, set: setStore } = writable(painted);
  let current = painted;
  let interacted = false;
  function apply(theme2, user) {
    current = theme2;
    reflectAttribute(theme2);
    setStore(theme2);
    mirrorLocal$7(theme2);
    if (user) {
      interacted = true;
      void persistStore$7(theme2);
    }
    void syncNativeWindow(theme2);
  }
  return {
    subscribe,
    set: (theme2) => apply(theme2, true),
    toggle: () => apply(current === "dark" ? "light" : "dark", true),
    /** Reconcile with the canonical tauri-plugin-store value once the Tauri API is
     *  reachable (called from the layout's onMount). */
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE$7);
        const saved = await store.get(STORE_KEY$7);
        if (!interacted && (saved === "light" || saved === "dark")) apply(saved, false);
      } catch {
      }
    }
  };
}
const theme = createTheme();
const dialogs = writable([]);
const COMMANDS = [{ kind: "command", id: "toggle-streamer", label: "Toggle streamer mode" }];
function hostHaystack(h) {
  return `${h.name} ${h.hostname} ${h.user} ${h.tags.join(" ")}`.toLowerCase();
}
function sessionHaystack(s) {
  return `${s.hostName} ${s.kind}`.toLowerCase();
}
function matches(haystack, query) {
  return query.toLowerCase().split(/\s+/).filter(Boolean).every((token) => haystack.includes(token));
}
function paletteItems(mode, hosts2, sessions2, query) {
  const hostRows = firstOfEachName(hosts2).filter((h) => matches(hostHaystack(h), query)).map((host) => ({ kind: "host", host }));
  if (mode === "pickHost") return hostRows;
  const sessionRows = sessions2.filter((s) => matches(sessionHaystack(s), query)).map((session) => ({ kind: "session", session }));
  const commandRows = COMMANDS.filter((c) => matches(c.label.toLowerCase(), query));
  return [...sessionRows, ...hostRows, ...commandRows];
}
function hostStatusDot(status) {
  switch (status?.kind) {
    case "connected":
      return "ok";
    case "failed":
      return "off";
    default:
      return "unknown";
  }
}
function createPalette() {
  const { subscribe, set } = writable({ open: false, mode: "navigate" });
  let pending = null;
  function settle(host) {
    const resolve = pending;
    pending = null;
    resolve?.(host);
  }
  return {
    subscribe,
    /** ⌘K navigator: jump to an open session or open a host. */
    open() {
      settle(null);
      set({ open: true, mode: "navigate" });
    },
    /** Action-scoped host picker; resolves with the chosen host, or null if dismissed. */
    pickHost() {
      settle(null);
      set({ open: true, mode: "pickHost" });
      return new Promise((resolve) => pending = resolve);
    },
    /** Picker mode: hand the chosen host back to the caller and close. */
    choose(host) {
      settle(host);
      set({ open: false, mode: "navigate" });
    },
    close() {
      settle(null);
      set({ open: false, mode: "navigate" });
    }
  };
}
const palette = createPalette();
const isMac = /Mac/.test(navigator.userAgent);
const LOCAL_KEY$6 = "omnyssh-sidebar-collapsed";
const STORE_FILE$6 = "settings.json";
const STORE_KEY$6 = "sidebarCollapsed";
function mirroredCollapsed() {
  try {
    return localStorage.getItem(LOCAL_KEY$6) === "true";
  } catch {
    return false;
  }
}
function mirrorLocal$6(collapsed) {
  try {
    localStorage.setItem(LOCAL_KEY$6, String(collapsed));
  } catch {
  }
}
async function persistStore$6(collapsed) {
  try {
    const { load } = await import("@tauri-apps/plugin-store");
    const store = await load(STORE_FILE$6);
    await store.set(STORE_KEY$6, collapsed);
    await store.save();
  } catch {
  }
}
function createSidebarCollapsed() {
  const initial = mirroredCollapsed();
  const { subscribe, set: setStore } = writable(initial);
  let current = initial;
  let interacted = false;
  function apply(collapsed, user) {
    current = collapsed;
    setStore(collapsed);
    mirrorLocal$6(collapsed);
    if (user) {
      interacted = true;
      void persistStore$6(collapsed);
    }
  }
  return {
    subscribe,
    set: (collapsed) => apply(collapsed, true),
    toggle: () => apply(!current, true),
    /** Reconcile with the canonical tauri-plugin-store value once the Tauri API is
     *  reachable (called from the layout's onMount). */
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE$6);
        const saved = await store.get(STORE_KEY$6);
        if (!interacted && typeof saved === "boolean") apply(saved, false);
      } catch {
      }
    }
  };
}
const sidebarCollapsed = createSidebarCollapsed();
const streamerChordLabel = isMac ? "⌘⇧S" : "Ctrl+Shift+S";
const LOCAL_KEY$5 = "omnyssh-refresh-interval";
const STORE_FILE$5 = "settings.json";
const STORE_KEY$5 = "refreshInterval";
const REFRESH_OPTIONS = [10, 30, 60, 120, 300];
const DEFAULT = 30;
function clampInterval(value) {
  const n = typeof value === "number" ? value : Number(value);
  return Number.isFinite(n) && n >= 1 ? Math.round(n) : DEFAULT;
}
function mirrored$3() {
  try {
    const raw = localStorage.getItem(LOCAL_KEY$5);
    return raw == null ? DEFAULT : clampInterval(raw);
  } catch {
    return DEFAULT;
  }
}
function mirrorLocal$5(seconds) {
  try {
    localStorage.setItem(LOCAL_KEY$5, String(seconds));
  } catch {
  }
}
async function persistStore$5(seconds) {
  try {
    const { load } = await import("@tauri-apps/plugin-store");
    const store = await load(STORE_FILE$5);
    await store.set(STORE_KEY$5, seconds);
    await store.save();
  } catch {
  }
}
function createRefreshInterval() {
  const initial = mirrored$3();
  const { subscribe, set: setStore } = writable(initial);
  let interacted = false;
  function apply(seconds, user) {
    const value = clampInterval(seconds);
    setStore(value);
    mirrorLocal$5(value);
    if (user) {
      interacted = true;
      void persistStore$5(value);
    }
  }
  return {
    subscribe,
    set: (seconds) => apply(seconds, true),
    /** Reconcile with the canonical tauri-plugin-store value once Tauri is reachable. */
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE$5);
        const saved = await store.get(STORE_KEY$5);
        if (!interacted && typeof saved === "number") apply(saved, false);
      } catch {
      }
    }
  };
}
const refreshInterval = createRefreshInterval();
const LOCAL_KEY$4 = "omnyssh-tray";
const STORE_FILE$4 = "settings.json";
const STORE_KEY$4 = "tray";
const OFF = { minimizeToTray: false, closeToTray: false };
function readBehavior(value) {
  const v = value ?? {};
  return { minimizeToTray: v.minimizeToTray === true, closeToTray: v.closeToTray === true };
}
function mirrored$2() {
  try {
    const raw = localStorage.getItem(LOCAL_KEY$4);
    return raw == null ? OFF : readBehavior(JSON.parse(raw));
  } catch {
    return OFF;
  }
}
function mirrorLocal$4(behavior) {
  try {
    localStorage.setItem(LOCAL_KEY$4, JSON.stringify(behavior));
  } catch {
  }
}
async function persistStore$4(behavior) {
  try {
    const { load } = await import("@tauri-apps/plugin-store");
    const store = await load(STORE_FILE$4);
    await store.set(STORE_KEY$4, behavior);
    await store.save();
  } catch {
  }
}
function createTrayBehavior() {
  const initial = mirrored$2();
  const { subscribe, set: setStore } = writable(initial);
  let current = initial;
  let interacted = false;
  function apply(behavior, user) {
    current = behavior;
    setStore(behavior);
    mirrorLocal$4(behavior);
    if (user) {
      interacted = true;
      void persistStore$4(behavior);
    }
  }
  return {
    subscribe,
    /** Change one or both settings, as the user did. */
    update: (change) => apply({ ...current, ...change }, true),
    /** Reconcile with the canonical tauri-plugin-store value once Tauri is reachable. */
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE$4);
        const saved = await store.get(STORE_KEY$4);
        if (!interacted && saved !== void 0) apply(readBehavior(saved), false);
      } catch {
      }
    }
  };
}
const trayBehavior = createTrayBehavior();
const traySupport = writable({ available: true, minimize: true });
const RIGHT_CLICK_OPTIONS = ["paste", "copyOrPaste", "menu", "off"];
const CLIPBOARD_DEFAULTS = {
  copyOnSelect: true,
  rightClick: "paste",
  middleClickPaste: true,
  trimTrailingWhitespace: true,
  confirmMultiLinePaste: false
};
const LOCAL_KEY$3 = "omnyssh-clipboard";
const STORE_FILE$3 = "settings.json";
const STORE_KEY$3 = "clipboard";
function readPrefs(value) {
  const v = value && typeof value === "object" ? value : {};
  const bool = (key) => typeof v[key] === "boolean" ? v[key] : CLIPBOARD_DEFAULTS[key];
  const rightClick = RIGHT_CLICK_OPTIONS.includes(v.rightClick) ? v.rightClick : CLIPBOARD_DEFAULTS.rightClick;
  return {
    copyOnSelect: bool("copyOnSelect"),
    rightClick,
    middleClickPaste: bool("middleClickPaste"),
    trimTrailingWhitespace: bool("trimTrailingWhitespace"),
    confirmMultiLinePaste: bool("confirmMultiLinePaste")
  };
}
function mirrored$1() {
  try {
    const raw = localStorage.getItem(LOCAL_KEY$3);
    return raw == null ? { ...CLIPBOARD_DEFAULTS } : readPrefs(JSON.parse(raw));
  } catch {
    return { ...CLIPBOARD_DEFAULTS };
  }
}
function mirrorLocal$3(prefs) {
  try {
    localStorage.setItem(LOCAL_KEY$3, JSON.stringify(prefs));
  } catch {
  }
}
async function persistStore$3(prefs) {
  try {
    const { load } = await import("@tauri-apps/plugin-store");
    const store = await load(STORE_FILE$3);
    await store.set(STORE_KEY$3, prefs);
    await store.save();
  } catch {
  }
}
function createClipboardPrefs() {
  const initial = mirrored$1();
  const { subscribe, set: setStore } = writable(initial);
  let current = initial;
  let interacted = false;
  function apply(prefs, user) {
    current = prefs;
    setStore(prefs);
    mirrorLocal$3(prefs);
    if (user) {
      interacted = true;
      void persistStore$3(prefs);
    }
  }
  return {
    subscribe,
    /** The current value, for event handlers that should not subscribe. */
    get: () => current,
    /** Change one or more settings, as the user did. */
    update: (change) => apply(readPrefs({ ...current, ...change }), true),
    /** Put every setting back to the PuTTY-style defaults. */
    reset: () => apply({ ...CLIPBOARD_DEFAULTS }, true),
    /** Reconcile with the canonical tauri-plugin-store value once Tauri is reachable. */
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE$3);
        const saved = await store.get(STORE_KEY$3);
        if (!interacted && saved !== void 0) apply(readPrefs(saved), false);
      } catch {
      }
    }
  };
}
const clipboardPrefs = createClipboardPrefs();
const LOCAL_KEY$2 = "omnyssh-dashboard-view";
const STORE_FILE$2 = "settings.json";
const STORE_KEY$2 = "dashboardView";
const SORTS = ["custom", "name", "status"];
const strings = (v) => Array.isArray(v) ? [...new Set(v.filter((s) => typeof s === "string"))] : [];
function parseView(raw) {
  const v = typeof raw === "object" && raw !== null ? raw : {};
  return {
    groupByTag: typeof v.groupByTag === "boolean" ? v.groupByTag : false,
    collapsed: strings(v.collapsed),
    sort: SORTS.find((s) => s === v.sort) ?? "custom",
    order: strings(v.order)
  };
}
function mirroredView() {
  try {
    const raw = localStorage.getItem(LOCAL_KEY$2);
    return parseView(raw ? JSON.parse(raw) : null);
  } catch {
    return parseView(null);
  }
}
function mirrorLocal$2(view) {
  try {
    localStorage.setItem(LOCAL_KEY$2, JSON.stringify(view));
  } catch {
  }
}
async function persistStore$2(view) {
  try {
    const { load } = await import("@tauri-apps/plugin-store");
    const store = await load(STORE_FILE$2);
    await store.set(STORE_KEY$2, view);
    await store.save();
  } catch {
  }
}
function createDashboardView() {
  const initial = mirroredView();
  const { subscribe, set: setStore } = writable(initial);
  let current = initial;
  let interacted = false;
  function apply(view, user) {
    current = view;
    setStore(view);
    mirrorLocal$2(view);
    if (user) {
      interacted = true;
      void persistStore$2(view);
    }
  }
  return {
    subscribe,
    toggleGroupByTag: () => apply({ ...current, groupByTag: !current.groupByTag }, true),
    /** Fold or unfold a section. */
    toggleCollapsed: (key) => apply(
      {
        ...current,
        collapsed: current.collapsed.includes(key) ? current.collapsed.filter((k) => k !== key) : [...current.collapsed, key]
      },
      true
    ),
    setSort: (sort) => apply({ ...current, sort }, true),
    /** Store a custom order, which is then what the dashboard shows. */
    setOrder: (order) => apply({ ...current, sort: "custom", order }, true),
    /** Reconcile with the canonical tauri-plugin-store value (called from the layout's onMount). */
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE$2);
        const saved = await store.get(STORE_KEY$2);
        if (!interacted && saved !== void 0) apply(parseView(saved), false);
      } catch {
      }
    }
  };
}
const dashboardView = createDashboardView();
const LOCAL_KEY$1 = "omnyssh-metric-thresholds";
const STORE_FILE$1 = "settings.json";
const STORE_KEY$1 = "metricThresholds";
const METRIC_KEYS = ["cpu", "ram", "disk", "gpu", "vram"];
const DEFAULT_THRESHOLD = {
  warn: 60,
  crit: 85,
  ignore: false
};
function clampPercent(value, fallback) {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.max(0, Math.min(100, Math.round(value)));
}
function parseRule(raw) {
  if (typeof raw !== "object" || raw === null) return void 0;
  const r = raw;
  const warn = clampPercent(r.warn, DEFAULT_THRESHOLD.warn);
  const crit = Math.max(warn, clampPercent(r.crit, DEFAULT_THRESHOLD.crit));
  const ignore = typeof r.ignore === "boolean" ? r.ignore : false;
  if (warn === DEFAULT_THRESHOLD.warn && crit === DEFAULT_THRESHOLD.crit && ignore === DEFAULT_THRESHOLD.ignore) {
    return void 0;
  }
  return { warn, crit, ignore };
}
function parseMap(raw) {
  if (typeof raw !== "object" || raw === null) return {};
  const out = {};
  for (const [hostName, hostRaw] of Object.entries(raw)) {
    if (typeof hostRaw !== "object" || hostRaw === null) continue;
    const hostRules = {};
    let hasAny = false;
    for (const key of METRIC_KEYS) {
      const rule = parseRule(hostRaw[key]);
      if (rule) {
        hostRules[key] = rule;
        hasAny = true;
      }
    }
    if (hasAny) out[hostName] = hostRules;
  }
  return out;
}
function resolveThreshold(thresholds, metric) {
  return thresholds?.[metric] ?? DEFAULT_THRESHOLD;
}
function evaluateMetricStatus(percent, rule) {
  if (rule.ignore) return "unknown";
  if (percent < rule.warn) return "ok";
  if (percent <= rule.crit) return "warn";
  return "crit";
}
function mirroredMap() {
  try {
    const raw = localStorage.getItem(LOCAL_KEY$1);
    return parseMap(raw ? JSON.parse(raw) : null);
  } catch {
    return {};
  }
}
function mirrorLocal$1(map) {
  try {
    localStorage.setItem(LOCAL_KEY$1, JSON.stringify(map));
  } catch {
  }
}
async function persistStore$1(map) {
  try {
    const { load } = await import("@tauri-apps/plugin-store");
    const store = await load(STORE_FILE$1);
    await store.set(STORE_KEY$1, map);
    await store.save();
  } catch {
  }
}
function createMetricThresholds() {
  const initial = mirroredMap();
  const { subscribe, set: setStore } = writable(initial);
  let current = initial;
  let interacted = false;
  function apply(next, user) {
    current = next;
    setStore(next);
    mirrorLocal$1(next);
    if (user) {
      interacted = true;
      void persistStore$1(next);
    }
  }
  return {
    subscribe,
    setHostThresholds(hostName, rules) {
      const next = { ...current };
      const cleaned = {};
      let hasAny = false;
      for (const key of METRIC_KEYS) {
        const parsed = parseRule(rules[key]);
        if (parsed) {
          cleaned[key] = parsed;
          hasAny = true;
        }
      }
      if (hasAny) next[hostName] = cleaned;
      else delete next[hostName];
      apply(next, true);
    },
    resetHostThresholds(hostName) {
      if (!(hostName in current)) return;
      const next = { ...current };
      delete next[hostName];
      apply(next, true);
    },
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE$1);
        const saved = await store.get(STORE_KEY$1);
        if (!interacted && saved !== void 0 && saved !== null) {
          apply(parseMap(saved), false);
        }
      } catch {
      }
    }
  };
}
const metricThresholds = createMetricThresholds();
const LOCAL_KEY = "valkyriessh-confirm-quit";
const STORE_FILE = "settings.json";
const STORE_KEY = "confirmQuit";
function mirrored() {
  try {
    return localStorage.getItem(LOCAL_KEY) !== "false";
  } catch {
    return true;
  }
}
function mirrorLocal(on) {
  try {
    localStorage.setItem(LOCAL_KEY, String(on));
  } catch {
  }
}
async function persistStore(on) {
  try {
    const { load } = await import("@tauri-apps/plugin-store");
    const store = await load(STORE_FILE);
    await store.set(STORE_KEY, on);
    await store.save();
  } catch {
  }
}
function createConfirmQuit() {
  const initial = mirrored();
  const { subscribe, set: setStore } = writable(initial);
  let current = initial;
  let interacted = false;
  function apply(on, user) {
    current = on;
    setStore(on);
    mirrorLocal(on);
    if (!user) return Promise.resolve();
    interacted = true;
    return persistStore(on);
  }
  return {
    subscribe,
    /** Resolves once saved: "Don't ask again" quits right after, and must not lose it. */
    set: (on) => apply(on, true),
    toggle: () => void apply(!current, true),
    /** Reconcile with the canonical tauri-plugin-store value once Tauri is reachable. */
    async hydrate() {
      try {
        const { load } = await import("@tauri-apps/plugin-store");
        const store = await load(STORE_FILE);
        const saved = await store.get(STORE_KEY);
        if (!interacted && typeof saved === "boolean") void apply(saved, false);
      } catch {
      }
    }
  };
}
const confirmQuit = createConfirmQuit();
const quitPrompt = writable(null);
function Modal($$renderer, $$props) {
  $$renderer.component(($$renderer2) => {
    var $$store_subs;
    let { label, onClose, backdropCloses = true, children } = $$props;
    const id = Symbol("dialog");
    dialogs.update((open) => [...open, id]);
    onDestroy(() => dialogs.update((open) => open.filter((d) => d !== id)));
    const layer = derived$1(() => 50 + store_get($$store_subs ??= {}, "$dialogs", dialogs).indexOf(id));
    $$renderer2.push(`<div class="fixed inset-0 flex items-start justify-center px-4 pt-[12vh]"${attr_style(`z-index: ${stringify(layer())};`)} role="dialog" aria-modal="true"${attr("aria-label", label)}><button type="button" tabindex="-1" aria-label="Dismiss" class="absolute inset-0 bg-overlay"></button> <div class="relative flex max-h-[76vh] w-full max-w-lg flex-col overflow-hidden rounded-2xl border border-default bg-surface-raised shadow-soft">`);
    children($$renderer2);
    $$renderer2.push(`<!----></div></div>`);
    if ($$store_subs) unsubscribe_stores($$store_subs);
  });
}
export {
  settlePassword as A,
  evaluateMetricStatus as B,
  onDestroy as C,
  DEFAULT_THRESHOLD as D,
  dashboardView as E,
  clipboardPrefs as F,
  REFRESH_OPTIONS as G,
  refreshInterval as H,
  notificationTimeout as I,
  trayBehavior as J,
  confirmQuit as K,
  formatBytes as L,
  Modal as M,
  NOTIFICATION_TIMEOUT_OPTIONS as N,
  formatDate as O,
  CANCELLED as P,
  transferState as Q,
  REVEALS_NOTHING as R,
  rootOf as S,
  markedEntries as T,
  activeEntity as a,
  theme as b,
  commands as c,
  sessionTitle as d,
  sessionStatusDot as e,
  sessionLabel as f,
  sidebarCollapsed as g,
  hosts as h,
  isMac as i,
  maskText as j,
  streamerMode as k,
  lastError as l,
  metricThresholds as m,
  streamerChordLabel as n,
  hostStatusDot as o,
  palette as p,
  quitPrompt as q,
  resolveThreshold as r,
  sessions as s,
  traySupport as t,
  displayHostname as u,
  paletteItems as v,
  passphrasePrompt as w,
  settlePassphrase as x,
  passwordPrompt as y,
  displayLogin as z
};
