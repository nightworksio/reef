// Starts the editor: its glue, and the wasm it reads, each by the name
// .github/scripts/editor.sh gives it. No script is written into the page, as
// what the page may run says (`reef_server::pages::POLICY`).
import start from "./editor.js";

try {
  await start({ module_or_path: new URL("./editor.wasm", import.meta.url) });
} catch {
  document.getElementById("loading")?.remove();
  document.getElementById("stopped")?.removeAttribute("hidden");
}
