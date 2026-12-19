// The platform the webview runs on, from its user agent: WKWebView says Macintosh,
// WebView2 Windows NT, WebKitGTK X11; Linux. app.html makes the same macOS test for the
// title-bar inset, and the e2e suite emulates a platform by its user agent alone.
export const isMac = /Mac/.test(navigator.userAgent);
export const isWindows = /Windows/.test(navigator.userAgent);
// Android WebView reports its OS in the UA; phones get touch-first layout tweaks.
export const isAndroid = /Android/.test(navigator.userAgent);
/** iOS uses WKWebView too; Tauri's desktop-only window transparency API is unavailable. */
export const isIOS = /iPhone|iPad|iPod/.test(navigator.userAgent);
export const isMobile = isAndroid || isIOS;

/** An OS drag-and-drop position in CSS pixels. Tauri passes on what the webview
 *  reports: WebView2 counts physical pixels, WKWebView and WebKitGTK the window's
 *  logical ones, each `scale` (the window's scale factor) physical pixels wide. Those
 *  are CSS pixels while the page renders at the window's scale; WebKitGTK under
 *  GDK_SCALE=2 with GDK_DPI_SCALE=0.5 renders it at 1. */
export function dropPoint(
  position: { x: number; y: number },
  scale?: number | null,
  windows = isWindows,
  ratio = globalThis.devicePixelRatio || 1
): { x: number; y: number } {
  const k = windows ? 1 / ratio : (scale ?? ratio) / ratio;
  return { x: position.x * k, y: position.y * k };
}
