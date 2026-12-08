import { mountApp } from "./App.ts";
import "./styles.css";

window.addEventListener("DOMContentLoaded", () => {
  const root = document.querySelector<HTMLElement>("#app");
  if (root) {
    void mountApp(root);
  }
});
