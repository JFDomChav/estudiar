// Diálogo para crear un chat de dudas a partir de un fragmento citado.

import { el } from "../core/dom.js";
import { createDialog } from "./dialog.js";

function preview(text, max = 1200) {
  const value = String(text || "").trim();
  return value.length > max ? `${value.slice(0, max).trimEnd()}…` : value;
}

export function openForkDialog({ quote = "", messageId = "" } = {}) {
  return new Promise((resolve) => {
    let result = null;

    const quoteBox = el("pre", {
      class: "fork-quote",
      text: preview(quote) || "Sin fragmento citado: se copiará toda la conversación.",
    });

    const note = el("textarea", {
      class: "field__input field__input--textarea",
      rows: "5",
      maxlength: "4000",
      placeholder:
        "¿Qué duda tienes sobre este fragmento? Ej.: no entiendo el segundo paso, explícamelo con otro ejemplo.",
      autofocus: true,
    });

    const error = el("p", { class: "form-error", role: "alert" });

    const form = el(
      "form",
      { class: "fork-form", novalidate: true },
      el(
        "div",
        { class: "form-section" },
        el("p", { class: "form-section__legend", text: "Fragmento citado" }),
        quoteBox,
      ),
      el(
        "div",
        { class: "form-section" },
        el(
          "label",
          { class: "field" },
          el(
            "span",
            { class: "field__label" },
            "Tu duda ",
            el("span", { class: "field__optional", text: "Recomendado" }),
          ),
          note,
        ),
      ),
      el("p", {
        class: "fork-hint",
        text: "Se abrirá en una pestaña aparte. La conversación principal no cambiará.",
      }),
      error,
    );

    const cancel = el(
      "button",
      { class: "btn btn--ghost", type: "button", onclick: () => dialog.close("cancel") },
      "Cancelar",
    );
    const submit = el(
      "button",
      { class: "btn btn--primary", type: "button", onclick: submitFork },
      "Crear chat de dudas",
    );

    const dialog = createDialog({
      title: "Preguntar sobre un fragmento",
      description:
        "Crea un chat paralelo con el contexto de esta conversación para resolver una duda paso a paso.",
      body: form,
      footer: [cancel, submit],
      size: "md",
      onClose: () => resolve(result),
    });

    function submitFork() {
      const text = note.value.trim();
      if (!text && !quote) {
        error.textContent = "Selecciona un fragmento o escribe tu duda.";
        note.focus();
        return;
      }
      error.textContent = "";
      result = { quote, messageId, note: text };
      dialog.close("confirm");
    }

    note.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
        event.preventDefault();
        submitFork();
      }
    });

    window.requestAnimationFrame(() => note.focus());
  });
}
