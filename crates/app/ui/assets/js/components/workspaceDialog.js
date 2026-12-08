// Diálogo para crear una sesión (contenedor de conversaciones).

import { el } from "../core/dom.js";
import { createDialog } from "./dialog.js";

export function openWorkspaceDialog({ onCreate } = {}) {
  return new Promise((resolve) => {
    let created = null;
    let busy = false;

    const formId = `workspace-${Math.random().toString(36).slice(2)}`;
    const title = el("input", {
      class: "field__input",
      type: "text",
      name: "title",
      maxlength: "80",
      placeholder: "Ej.: Cálculo diferencial, Historia de Roma…",
      autocomplete: "off",
      autofocus: true,
    });
    const description = el("textarea", {
      class: "field__input field__input--textarea",
      name: "description",
      rows: "3",
      maxlength: "300",
      placeholder: "Opcional: qué quieres estudiar en esta sesión.",
    });
    const error = el("p", { class: "form-error", role: "alert" });

    const form = el(
      "form",
      { class: "new-session", id: formId, novalidate: true },
      el(
        "div",
        { class: "form-section" },
        el(
          "label",
          { class: "field" },
          el("span", { class: "field__label", text: "Nombre de la sesión" }),
          title,
        ),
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
            "Descripción ",
            el("span", { class: "field__optional", text: "Opcional" }),
          ),
          description,
        ),
      ),
      error,
    );

    const cancel = el(
      "button",
      { class: "btn btn--ghost", type: "button", onclick: () => dialog.close("cancel") },
      "Cancelar",
    );
    const submit = el(
      "button",
      { class: "btn btn--primary", type: "submit", form: formId },
      "Crear sesión",
    );

    const dialog = createDialog({
      title: "Nueva sesión",
      description:
        "Una sesión agrupa todas las conversaciones de un mismo tema o materia.",
      body: form,
      footer: [cancel, submit],
      size: "sm",
      onClose: () => resolve(created),
    });

    function setBusy(value) {
      busy = value;
      for (const control of form.querySelectorAll("input, textarea, button")) {
        control.disabled = value;
      }
      cancel.disabled = value;
      submit.disabled = value;
      submit.textContent = value ? "Creando…" : "Crear sesión";
      dialog.setDismissible(!value);
    }

    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      if (busy) {
        return;
      }
      const name = title.value.trim();
      if (!name) {
        error.textContent = "Escribe un nombre para la sesión.";
        title.focus();
        return;
      }
      error.textContent = "";
      setBusy(true);
      try {
        created = await onCreate({
          title: name,
          description: description.value.trim() || null,
        });
        dialog.close("created");
      } catch (failure) {
        error.textContent =
          failure?.message || "No pudimos crear la sesión. Inténtalo de nuevo.";
        setBusy(false);
      }
    });
  });
}
