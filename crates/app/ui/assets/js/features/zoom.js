// Tamaño del texto de toda la interfaz.
//
// Se controla con botones, con Ctrl/Cmd + rueda y con Ctrl/Cmd + +/-/0.
// El valor se guarda para la próxima visita.

import { readNumber, writeNumber } from "../core/storage.js";

const MIN = 0.8;
const MAX = 2;
const STEP = 0.1;
const KEY = "zoom";

let scale = clamp(readNumber(KEY, 1));
let initialized = false;
const listeners = new Set();

function clamp(value) {
  return Math.min(MAX, Math.max(MIN, Math.round(value * 10) / 10));
}

function apply(next, persist = true) {
  const clamped = clamp(next);
  if (clamped === scale && persist) {
    return;
  }
  scale = clamped;
  document.documentElement.style.setProperty("--ui-scale", String(scale));
  if (persist) {
    writeNumber(KEY, scale);
  }
  for (const listener of listeners) {
    listener(scale);
  }
}

export const zoom = {
  get value() {
    return scale;
  },
  get percent() {
    return Math.round(scale * 100);
  },
  get canIncrease() {
    return scale < MAX - 0.001;
  },
  get canDecrease() {
    return scale > MIN + 0.001;
  },
  increase() {
    apply(scale + STEP);
  },
  decrease() {
    apply(scale - STEP);
  },
  reset() {
    apply(1);
  },
  subscribe(listener) {
    listeners.add(listener);
    listener(scale);
    return () => listeners.delete(listener);
  },
  init() {
    if (initialized) {
      return;
    }
    initialized = true;
    apply(scale, false);

    window.addEventListener(
      "wheel",
      (event) => {
        if (!event.ctrlKey && !event.metaKey) {
          return;
        }
        event.preventDefault();
        apply(scale + (event.deltaY < 0 ? STEP : -STEP));
      },
      { passive: false },
    );

    window.addEventListener("keydown", (event) => {
      if (!event.ctrlKey && !event.metaKey) {
        return;
      }
      if (event.key === "+" || event.key === "=") {
        event.preventDefault();
        apply(scale + STEP);
      } else if (event.key === "-") {
        event.preventDefault();
        apply(scale - STEP);
      } else if (event.key === "0") {
        event.preventDefault();
        apply(1);
      }
    });
  },
};
