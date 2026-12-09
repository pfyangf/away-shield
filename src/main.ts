import { mountApp } from "./App.ts";
import "./styles.css";

function boot(): void {
  const root = document.querySelector<HTMLElement>("#app");
  if (root) {
    void mountApp(root);
  }
}

// Module scripts are deferred, but if this bundle ever runs after the document
// has finished parsing, DOMContentLoaded has already fired and a listener added
// now would never run — leaving the window blank. Boot immediately in that case.
if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", boot);
} else {
  boot();
}
