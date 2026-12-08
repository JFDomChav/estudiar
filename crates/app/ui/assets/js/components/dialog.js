// Diálogos modales basados en <dialog> nativo.

import { el } from "../core/dom.js";
import { icon } from "./icons.js";

function focusFirst(panel) {
  const target = panel.querySelector(
    "[autofocus], input, textarea, select, button:not([disabled])",
  );
  if (target) {
    target.focus();
  }
}

export function createDialog({
  title,
  description = "",
  body = null,
  footer = null,
  size = "md",
  dismissible = true,
  onClose,
}) {
  let canDismiss = dismissible;
  const titleId = `dialog-title-${Math.random().toString(36).slice(2)}`;

  const closeButton = el(
    "button",
    {
      class: "icon-btn dialog__close",
      type: "button",
      "aria-label": "Cerrar",
      onclick: () => close("button"),
    },
    icon("x", 18),
  );

  const head = el(
    "header",
    { class: "dialog__head" },
    el(
      "div",
      { class: "dialog__heading" },
      el("h2", { class: "dialog__title", id: titleId, text: title }),
      description ? el("p", { class: "dialog__description", text: description }) : null,
    ),
    canDismiss ? closeButton : null,
  );

  const bodyNode = el("div", { class: "dialog__body" });
  if (body) {
    bodyNode.append(body);
  }

  const footerNode = footer
    ? el("footer", { class: "dialog__footer" }, ...[footer].flat(Infinity))
    : null;

  const panel = el(
    "div",
    { class: "dialog__panel" },
    head,
    bodyNode,
    footerNode,
  );

  const dialog = el(
    "dialog",
    { class: `dialog dialog--${size}`, "aria-labelledby": titleId },
    panel,
  );

  let finished = false;
  function finish(reason) {
    if (finished) {
      return;
    }
    finished = true;
    dialog.remove();
    if (onClose) {
      onClose(reason);
    }
  }

  function close(reason = "close") {
    if (dialog.open) {
      dialog.close(reason);
    } else {
      finish(reason);
    }
  }

  function setDismissible(value) {
    canDismiss = value;
    closeButton.disabled = !value;
    closeButton.hidden = !value;
  }

  dialog.addEventListener("cancel", (event) => {
    if (!canDismiss) {
      event.preventDefault();
    }
  });
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog && canDismiss) {
      close("backdrop");
    }
  });
  dialog.addEventListener("close", () => finish(dialog.returnValue || "close"));

  document.body.append(dialog);
  dialog.showModal();
  window.requestAnimationFrame(() => focusFirst(panel));

  return { dialog, panel, body: bodyNode, footer: footerNode, close, setDismissible };
}

export function confirmDialog({
  title,
  message,
  confirmLabel = "Aceptar",
  cancelLabel = "Cancelar",
  danger = false,
}) {
  return new Promise((resolve) => {
    let answered = false;

    const cancel = el(
      "button",
      { class: "btn btn--ghost", type: "button", onclick: () => close() },
      cancelLabel,
    );
    const accept = el(
      "button",
      {
        class: `btn ${danger ? "btn--danger" : "btn--primary"}`,
        type: "button",
        onclick: () => {
          answered = true;
          close();
          resolve(true);
        },
      },
      confirmLabel,
    );

    const dialog = createDialog({
      title,
      body: el("p", { class: "dialog__message", text: message }),
      footer: [cancel, accept],
      size: "sm",
      onClose: () => {
        if (!answered) {
          resolve(false);
        }
      },
    });

    // `close` se declara después para que el manejador pueda usarla.
    function close() {
      dialog.close("cancel");
    }
  });
}

export function promptDialog({
  title,
  label,
  value = "",
  placeholder = "",
  confirmLabel = "Guardar",
  maxLength = 80,
  validate,
}) {
  return new Promise((resolve) => {
    let answered = false;
    const input = el("input", {
      class: "field__input",
      type: "text",
      value,
      placeholder,
      maxlength: String(maxLength),
      autocomplete: "off",
      spellcheck: "false",
    });
    const error = el("p", { class: "field__error", role: "alert" });
    const field = el(
      "label",
      { class: "field" },
      el("span", { class: "field__label", text: label }),
      input,
      error,
    );

    const cancel = el(
      "button",
      { class: "btn btn--ghost", type: "button", onclick: () => dialog.close("cancel") },
      "Cancelar",
    );
    const accept = el(
      "button",
      {
        class: "btn btn--primary",
        type: "button",
        onclick: () => submit(),
      },
      confirmLabel,
    );

    const dialog = createDialog({
      title,
      body: field,
      footer: [cancel, accept],
      size: "sm",
      onClose: () => {
        if (!answered) {
          resolve(null);
        }
      },
    });

    function updateState() {
      error.textContent = "";
      accept.disabled = input.value.trim().length === 0;
    }

    function submit() {
      const next = input.value.trim();
      if (!next) {
        error.textContent = "Escribe un título.";
        input.focus();
        return;
      }
      if (validate) {
        const message = validate(next);
        if (message) {
          error.textContent = message;
          input.focus();
          return;
        }
      }
      answered = true;
      dialog.close("confirm");
      resolve(next);
    }

    input.addEventListener("input", updateState);
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        submit();
      }
    });
    updateState();
    window.requestAnimationFrame(() => {
      input.focus();
      input.select();
    });
  });
}
