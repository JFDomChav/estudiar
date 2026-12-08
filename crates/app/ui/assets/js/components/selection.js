// Herramienta flotante para citar o copiar el fragmento seleccionado.

import { el } from "../core/dom.js";
import { copyToClipboard, selectionToMarkdown } from "../markdown/renderer.js";
import { icon } from "./icons.js";

export function createSelectionToolbar({ container, onCite }) {
  let quote = "";
  let messageId = "";
  let timer = 0;

  const citeLabel = el("span", { text: "Citar" });
  const citeButton = el(
    "button",
    {
      class: "selection-toolbar__button selection-toolbar__button--cite",
      type: "button",
      "aria-label": "Citar este fragmento y crear un chat de dudas",
    },
    icon("chat", 15),
    citeLabel,
  );

  const copyLabel = el("span", { text: "Copiar" });
  const copyButton = el(
    "button",
    {
      class: "selection-toolbar__button",
      type: "button",
      "aria-label": "Copiar el fragmento como Markdown",
    },
    icon("copy", 15),
    copyLabel,
  );

  const toolbar = el(
    "div",
    { class: "selection-toolbar", role: "toolbar", "aria-label": "Fragmento seleccionado", hidden: true },
    citeButton,
    copyButton,
  );

  document.body.append(toolbar);

  function hide() {
    toolbar.hidden = true;
  }

  function place(range) {
    const rect = range.getBoundingClientRect();
    if (!rect || (rect.width === 0 && rect.height === 0)) {
      hide();
      return;
    }
    toolbar.hidden = false;
    const width = toolbar.offsetWidth || 170;
    const left = Math.min(
      Math.max(8, rect.left + rect.width / 2 - width / 2),
      window.innerWidth - width - 8,
    );
    const top = Math.max(8, rect.top - (toolbar.offsetHeight || 38) - 8);
    toolbar.style.left = `${left}px`;
    toolbar.style.top = `${top}px`;
  }

  function refresh() {
    const selection = window.getSelection();
    if (!selection || selection.isCollapsed || selection.rangeCount === 0) {
      hide();
      return;
    }
    const range = selection.getRangeAt(0);
    if (
      !container.contains(range.startContainer) &&
      !container.contains(range.endContainer)
    ) {
      hide();
      return;
    }

    const next = selectionToMarkdown(selection, container);
    if (!next) {
      hide();
      return;
    }

    quote = next;
    const anchor =
      range.startContainer.nodeType === Node.ELEMENT_NODE
        ? range.startContainer
        : range.startContainer.parentElement;
    const message = anchor ? anchor.closest("[data-message-id]") : null;
    messageId = message?.dataset.messageId || "";
    place(range);
  }

  function schedule() {
    window.clearTimeout(timer);
    timer = window.setTimeout(refresh, 20);
  }

  container.addEventListener("mouseup", schedule);
  container.addEventListener("keyup", schedule);
  container.addEventListener("scroll", hide, { passive: true });
  window.addEventListener("resize", hide);

  document.addEventListener("pointerdown", (event) => {
    if (toolbar.hidden) {
      return;
    }
    if (!toolbar.contains(event.target)) {
      hide();
    }
  });

  toolbar.addEventListener("pointerdown", (event) => {
    // No perder la selección al pulsar los botones.
    event.preventDefault();
  });

  copyButton.addEventListener("click", async () => {
    const ok = await copyToClipboard(quote);
    const original = copyLabel.textContent;
    copyLabel.textContent = ok ? "Copiado" : "No se pudo";
    window.setTimeout(() => {
      copyLabel.textContent = original;
    }, 1400);
  });

  citeButton.addEventListener("click", () => {
    if (!quote) {
      return;
    }
    hide();
    onCite?.({ quote, messageId });
  });

  return {
    element: toolbar,
    quote: () => quote,
    hide,
  };
}
