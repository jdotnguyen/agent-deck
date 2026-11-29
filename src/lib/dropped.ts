// Files dropped from Explorer onto a terminal: their paths are typed into the
// tab, as Windows Terminal does. The page cannot see a dropped file's path, so
// it hands the files to WebView2, whose host reads the paths and sends them
// back as `files-dropped` (design.md, "Dropped files").

/** The key of the message the backend looks for; the value is the tab. */
export const DROP_KEY = 'agentDeckDrop';

/** The paths as typed: each in quotes if it has a space, then one space apart. */
export function dropText(paths: string[]): string {
  return paths
    .filter((path) => path !== '')
    .map((path) => (/\s/.test(path) ? `"${path}"` : path))
    .join(' ');
}

interface WebView2 {
  postMessageWithAdditionalObjects(message: unknown, objects: ArrayLike<File>): void;
}

/**
 * Hands `files` dropped on `tab` to the host. False where there is no WebView2,
 * as in a plain browser, so nothing can be typed.
 */
export function sendDroppedFiles(tab: string, files: ArrayLike<File>): boolean {
  const webview = (globalThis as { chrome?: { webview?: WebView2 } }).chrome?.webview;
  if (!webview?.postMessageWithAdditionalObjects || files.length === 0) return false;
  // A string, as every handler of these messages expects: wry's fails on any
  // other message, and WebView2 may then call no handler after it. Tauri reads
  // this as a command it does not know, and only logs that in the console.
  webview.postMessageWithAdditionalObjects(JSON.stringify({ [DROP_KEY]: tab }), files);
  return true;
}
