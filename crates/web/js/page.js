// Starts the page.
import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import "../style/base.css";
import "../style/shell.css";
import "../style/controls.css";
import "../style/views.css";
import "../style/panels.css";
import "../style/text.css";
import "../style/overlays.css";
import "../style/dialogs.css";
import "../style/library.css";
import "../style/small.css";
import "../style/contrast.css";
import start, { start_page } from "web.js";

const place = document.getElementById("start");
try {
  await start();
  start_page();
  place.remove();
  // From now on the page opens without a net.
  navigator.serviceWorker?.register("sw.js").catch((error) => console.warn("The page can't be kept:", error.message));
} catch (error) {
  console.error(error);
  const reason =
    typeof WebAssembly === "object"
      ? "The program can't start. Check the connection and load the page again."
      : "This browser can't run the program. Use a current version of Chrome, Edge, Firefox or Safari.";
  place.querySelector("p").textContent = `${reason} (${error.message})`;
}
