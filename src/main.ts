import { mountApp } from "./App";
import "./styles.css";

window.addEventListener("DOMContentLoaded", () => {
  const root = document.querySelector<HTMLElement>("#app");
  if (root) {
    mountApp(root);
  }
});
