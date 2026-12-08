// Avisos breves en la esquina inferior.

import { el } from "../core/dom.js";
import { icon } from "./icons.js";

let container = null;

function ensureContainer() {
  if (container && document.body.contains(container)) {
    return container;
  }
  container = el("div", {
    class: "toast-stack",
    role: "status",
    "aria-live": "polite",
    "aria-atomic": "false",
  });
  document.body.append(container);
  return container;
}

function removeToast(node) {
  node.classList.add("toast--leaving");
  window.setTimeout(() => node.remove(), 180);
}

export function toast(message, { type = "info", duration = 4200 } = {}) {
  const stack = ensureContainer();
  const iconName = type === "error" ? "alert" : type === "success" ? "check" : "sparkles";

  const node = el(
    "div",
    { class: `toast toast--${type}`, role: type === "error" ? "alert" : "status" },
    el("span", { class: "toast__icon" }, icon(iconName, 18)),
    el("p", { class: "toast__text", text: message }),
    el(
      "button",
      {
        class: "toast__close",
        type: "button",
        "aria-label": "Cerrar aviso",
        onclick: () => removeToast(node),
      },
      icon("x", 16),
    ),
  );

  stack.append(node);
  if (duration > 0) {
    window.setTimeout(() => removeToast(node), duration);
  }
  return node;
}
