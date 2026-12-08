// Selector de tema (preparado para más temas).

import { el } from "../core/dom.js";
import {
  THEMES,
  currentTheme,
  onThemeChange,
  setTheme,
} from "../features/theme.js";
import { icon } from "./icons.js";

function themeIcon(id) {
  return id === "light" ? "sun" : "sparkles";
}

export function createAppearancePicker() {
  const menu = el("div", { class: "appearance__menu", hidden: true });
  const label = el("span", { class: "appearance__current", text: "" });

  const trigger = el(
    "button",
    {
      class: "appearance__trigger",
      type: "button",
      "aria-haspopup": "true",
      "aria-expanded": "false",
    },
    el("span", { class: "appearance__icon" }, icon("sun", 18)),
    el(
      "span",
      { class: "appearance__text" },
      el("span", { class: "appearance__caption", text: "Tema" }),
      label,
    ),
    el("span", { class: "appearance__chevron" }, icon("chevronDown", 16)),
  );

  const options = new Map();
  for (const theme of THEMES) {
    const option = el(
      "button",
      {
        class: "appearance__option",
        type: "button",
        onclick: () => {
          setTheme(theme.id);
          close();
        },
      },
      el("span", { class: "appearance__option-icon" }, icon(themeIcon(theme.id), 18)),
      el(
        "span",
        { class: "appearance__option-text" },
        el("strong", { text: theme.label }),
        theme.hint ? el("small", { text: theme.hint }) : null,
      ),
      el("span", { class: "appearance__check" }, icon("check", 16)),
    );
    options.set(theme.id, option);
    menu.append(option);
  }

  const root = el("div", { class: "appearance" }, trigger, menu);

  function refresh() {
    const active = currentTheme();
    label.textContent = THEMES.find((theme) => theme.id === active)?.label || "Claro";
    trigger.querySelector(".appearance__icon").replaceChildren(
      icon(themeIcon(active), 18),
    );
    for (const [id, option] of options) {
      const selected = id === active;
      option.classList.toggle("is-selected", selected);
      option.setAttribute("aria-pressed", String(selected));
    }
  }

  function open() {
    menu.hidden = false;
    trigger.setAttribute("aria-expanded", "true");
    root.classList.add("is-open");
  }

  function close() {
    menu.hidden = true;
    trigger.setAttribute("aria-expanded", "false");
    root.classList.remove("is-open");
  }

  trigger.addEventListener("click", () => {
    if (menu.hidden) {
      open();
    } else {
      close();
    }
  });

  document.addEventListener("pointerdown", (event) => {
    if (!root.contains(event.target)) {
      close();
    }
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !menu.hidden) {
      close();
      trigger.focus();
    }
  });

  onThemeChange(refresh);
  refresh();

  return { element: root, close };
}
