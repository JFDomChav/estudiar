// Temas de la interfaz.
//
// Para añadir uno nuevo: define sus variables en `styles/tokens.css` con
// `[data-theme="id"]` y añade aquí su entrada. El resto de la interfaz no
// necesita cambios.

import { readString, writeString } from "../core/storage.js";

export const THEMES = [
  { id: "light", label: "Claro", hint: "Luminoso y suave" },
  // { id: "dark", label: "Oscuro", hint: "Para poca luz" },
];

const DEFAULT_THEME = "light";

function findTheme(id) {
  return THEMES.find((theme) => theme.id === id) || THEMES[0];
}

export function currentTheme() {
  return findTheme(readString("theme", DEFAULT_THEME)).id;
}

export function applyTheme(id) {
  const theme = findTheme(id);
  document.documentElement.setAttribute("data-theme", theme.id);
  document.documentElement.style.colorScheme = theme.id === "dark" ? "dark" : "light";
  return theme.id;
}

export function setTheme(id) {
  const applied = applyTheme(id);
  writeString("theme", applied);
  window.dispatchEvent(
    new CustomEvent("estudiar:theme", { detail: { theme: applied } }),
  );
  return applied;
}

export function initTheme() {
  applyTheme(currentTheme());
}

export function onThemeChange(listener) {
  const handler = (event) => listener(event.detail.theme);
  window.addEventListener("estudiar:theme", handler);
  return () => window.removeEventListener("estudiar:theme", handler);
}
