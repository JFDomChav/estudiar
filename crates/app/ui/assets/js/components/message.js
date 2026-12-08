// Mensajes del chat y su contenido enriquecido.

import { el } from "../core/dom.js";
import { formatClock } from "../core/time.js";
import { copyToClipboard, renderMarkdown } from "../markdown/renderer.js";
import { icon } from "./icons.js";

function avatar() {
  return el("div", { class: "message__avatar", "aria-hidden": "true" }, icon("sparkles", 18));
}

// Primera línea legible del razonamiento, sin marcas de Markdown.
function reasoningPreview(text, maxLength = 110) {
  const plain = String(text || "")
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/`([^`]*)`/g, "$1")
    .replace(/!\[[^\]]*\]\([^)]*\)/g, " ")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[#>*_~]/g, " ")
    .replace(/\s+/g, " ")
    .trim();

  return plain.length > maxLength
    ? `${plain.slice(0, maxLength).trimEnd()}…`
    : plain;
}

function createReasoning(reasoning) {
  const body = el("div", { class: "reasoning__body" });
  const preview = reasoningPreview(reasoning);

  const details = el(
    "details",
    { class: "reasoning" },
    el(
      "summary",
      { class: "reasoning__summary" },
      el("span", { class: "reasoning__icon", "aria-hidden": "true" }, icon("bulb", 16)),
      el("span", { class: "reasoning__label", text: "Razonamiento" }),
      preview
        ? el("span", { class: "reasoning__preview", text: preview })
        : null,
      el(
        "span",
        { class: "reasoning__chevron", "aria-hidden": "true" },
        icon("chevronDown", 15),
      ),
    ),
    body,
  );

  // El contenido completo solo se renderiza la primera vez que se abre.
  let rendered = false;
  details.addEventListener("toggle", () => {
    if (!details.open || rendered) {
      return;
    }
    rendered = true;
    body.append(renderMarkdown(reasoning));
  });

  return details;
}

async function copyWithFeedback(button, label, text) {
  const ok = await copyToClipboard(text);
  button.classList.toggle("is-copied", ok);
  const original = label.dataset.original || label.textContent;
  label.dataset.original = original;
  label.textContent = ok ? "Copiado" : "No se pudo";
  window.setTimeout(() => {
    label.textContent = original;
    button.classList.remove("is-copied");
  }, 1600);
}

function createAssistantMessage(message, { onCite } = {}) {
  const label = el("span", { text: "Copiar" });
  const copy = el(
    "button",
    {
      class: "message__action",
      type: "button",
      "aria-label": "Copiar respuesta",
    },
    icon("copy", 15),
    label,
  );
  copy.addEventListener("click", () =>
    copyWithFeedback(copy, label, message.content || ""),
  );

  const cite = onCite
    ? el(
        "button",
        {
          class: "message__action",
          type: "button",
          "aria-label": "Citar esta respuesta para crear un chat de dudas",
        },
        icon("chat", 15),
        el("span", { text: "Citar" }),
      )
    : null;
  if (cite) {
    cite.addEventListener("click", () =>
      onCite({ quote: message.content || "", messageId: message.id || "" }),
    );
  }

  const time = el("time", {
    class: "message__time",
    datetime: message.createdAt || "",
    text: formatClock(message.createdAt),
  });

  return el(
    "article",
    {
      class: "message message--assistant",
      "data-message-id": message.id || "",
    },
    avatar(),
    el(
      "div",
      { class: "message__content" },
      el(
        "div",
        { class: "message__meta" },
        el("span", { class: "message__author", text: "Estudiar" }),
        time,
      ),
      message.reasoning ? createReasoning(message.reasoning) : null,
      renderMarkdown(message.content || ""),
      el("div", { class: "message__actions" }, cite, copy),
    ),
  );
}

function createUserMessage(message) {
  return el(
    "article",
    { class: "message message--user", "data-message-id": message.id || "" },
    el(
      "div",
      { class: "message__bubble" },
      el("p", { class: "message__user-text", text: message.content || "" }),
    ),
  );
}

export function createMessage(message, options = {}) {
  return message.role === "user"
    ? createUserMessage(message)
    : createAssistantMessage(message, options);
}

export function createTypingIndicator() {
  return el(
    "article",
    {
      class: "message message--assistant message--typing",
      role: "status",
      "aria-label": "Pensando",
    },
    avatar(),
    el(
      "div",
      { class: "typing" },
      el(
        "span",
        { class: "typing__dots", "aria-hidden": "true" },
        el("span", { class: "typing__dot" }),
        el("span", { class: "typing__dot" }),
        el("span", { class: "typing__dot" }),
      ),
      el("span", { class: "typing__label", text: "Pensando…" }),
    ),
  );
}
