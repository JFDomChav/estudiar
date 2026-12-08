// Controles de tamaño de texto.

import { el } from "../core/dom.js";
import { zoom } from "../features/zoom.js";
import { icon } from "./icons.js";

export function createZoomControls() {
  const decrease = el(
    "button",
    {
      class: "zoom__btn",
      type: "button",
      "aria-label": "Reducir el tamaño del texto",
      title: "Reducir texto (Ctrl + −)",
      onclick: () => zoom.decrease(),
    },
    icon("minus", 16),
  );

  const value = el(
    "button",
    {
      class: "zoom__value",
      type: "button",
      "aria-label": "Restablecer el tamaño del texto",
      title: "Restablecer tamaño (Ctrl + 0)",
      onclick: () => zoom.reset(),
    },
    `${zoom.percent}%`,
  );

  const increase = el(
    "button",
    {
      class: "zoom__btn",
      type: "button",
      "aria-label": "Aumentar el tamaño del texto",
      title: "Aumentar texto (Ctrl + +)",
      onclick: () => zoom.increase(),
    },
    icon("plus", 16),
  );

  const group = el(
    "div",
    { class: "zoom", role: "group", "aria-label": "Tamaño del texto" },
    decrease,
    value,
    increase,
  );

  zoom.subscribe(() => {
    value.textContent = `${zoom.percent}%`;
    decrease.disabled = !zoom.canDecrease;
    increase.disabled = !zoom.canIncrease;
  });

  return group;
}
