// Cabecera de la conversación.

import { el } from "../core/dom.js";
import { icon } from "./icons.js";
import { createZoomControls } from "./zoomControls.js";

function cleanModalityTitle(title) {
  return String(title || "").replace(/\s*\([^)]*\)\s*$/, "");
}

export function createTopbar({
  onRename,
  onDelete,
  onToggleSidebar,
  onCollapse,
}) {
  const title = el("h1", { class: "topbar__title", id: "session-title", text: "Estudiar" });
  const subtitle = el("p", {
    class: "topbar__subtitle",
    id: "session-subtitle",
    text: "Tu espacio para aprender con calma.",
  });

  const menuPanel = el(
    "div",
    { class: "menu__panel", role: "menu", hidden: true },
    el(
      "button",
      {
        class: "menu__item",
        type: "button",
        role: "menuitem",
        onclick: () => {
          closeMenu();
          onRename?.();
        },
      },
      icon("pencil", 17),
      el("span", { text: "Cambiar título" }),
    ),
    el(
      "button",
      {
        class: "menu__item menu__item--danger",
        type: "button",
        role: "menuitem",
        onclick: () => {
          closeMenu();
          onDelete?.();
        },
      },
      icon("trash", 17),
      el("span", { text: "Eliminar conversación" }),
    ),
  );

  const menuButton = el(
    "button",
    {
      class: "icon-btn topbar__menu-btn",
      type: "button",
      "aria-label": "Opciones de la conversación",
      "aria-haspopup": "true",
      "aria-expanded": "false",
      title: "Opciones",
    },
    icon("more", 20),
  );

  const menu = el("div", { class: "menu" }, menuButton, menuPanel);

  function openMenu() {
    menuPanel.hidden = false;
    menuButton.setAttribute("aria-expanded", "true");
    menu.classList.add("is-open");
    menuPanel.querySelector("button")?.focus();
  }

  function closeMenu() {
    menuPanel.hidden = true;
    menuButton.setAttribute("aria-expanded", "false");
    menu.classList.remove("is-open");
  }

  menuButton.addEventListener("click", () => {
    if (menuPanel.hidden) {
      openMenu();
    } else {
      closeMenu();
    }
  });

  document.addEventListener("pointerdown", (event) => {
    if (!menu.contains(event.target)) {
      closeMenu();
    }
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !menuPanel.hidden) {
      closeMenu();
      menuButton.focus();
    }
  });

  const hamburger = el(
    "button",
    {
      class: "icon-btn topbar__hamburger",
      type: "button",
      "aria-label": "Mostrar u ocultar sesiones y conversaciones",
      "aria-expanded": "true",
      title: "Sesiones y conversaciones",
      onclick: () => onToggleSidebar?.(),
    },
    icon("menu", 20),
  );

  const collapseButton = el(
    "button",
    {
      class: "icon-btn topbar__collapse",
      type: "button",
      "aria-label": "Ocultar cabecera",
      title: "Ocultar cabecera",
      onclick: () => onCollapse?.(),
    },
    icon("chevronUp", 18),
  );

  const actions = el(
    "div",
    { class: "topbar__actions" },
    createZoomControls(),
    menu,
    collapseButton,
  );

  const element = el(
    "header",
    { class: "topbar" },
    hamburger,
    el("div", { class: "topbar__titles" }, title, subtitle),
    actions,
  );

  function update({ session = null }) {
    if (!session) {
      title.textContent = "Estudiar";
      subtitle.textContent = "Tu espacio para aprender con calma.";
      menuButton.disabled = true;
      menuButton.hidden = true;
      closeMenu();
      return;
    }

    title.textContent = session.title;
    subtitle.textContent = `${cleanModalityTitle(session.modalityTitle)} · Nivel ${String(
      session.levelLabel || "",
    ).toLowerCase()}`;
    menuButton.disabled = false;
    menuButton.hidden = false;
  }

  update({ session: null });

  function setSidebarExpanded(expanded) {
    hamburger.setAttribute("aria-expanded", expanded ? "true" : "false");
  }

  return { element, update, closeMenu, setSidebarExpanded };
}
