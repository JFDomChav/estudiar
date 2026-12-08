// Diálogo para empezar una conversación nueva.

import { el } from "../core/dom.js";
import { createDialog } from "./dialog.js";
import { icon, modalityIcon } from "./icons.js";

function cleanModalityTitle(title) {
  return String(title || "").replace(/\s*\([^)]*\)\s*$/, "");
}

export function openNewSessionDialog({
  modalities,
  levels,
  defaultModality,
  onCreate,
}) {
  return new Promise((resolve) => {
    let created = null;
    let busy = false;

    const formId = `new-session-${Math.random().toString(36).slice(2)}`;
    const selectedModality =
      modalities.some((modality) => modality.id === defaultModality)
        ? defaultModality
        : modalities[0]?.id;

    const modalityChoices = modalities.map((modality) =>
      el(
        "label",
        { class: "choice" },
        el("input", {
          class: "choice__input",
          type: "radio",
          name: "modality",
          value: modality.id,
          checked: modality.id === selectedModality,
        }),
        el(
          "span",
          { class: "choice__card" },
          el(
            "span",
            { class: "choice__icon", "aria-hidden": "true" },
            icon(modalityIcon(modality.id), 20),
          ),
          el(
            "span",
            { class: "choice__text" },
            el("strong", { class: "choice__title", text: cleanModalityTitle(modality.title) }),
            el("small", { class: "choice__description", text: modality.description }),
          ),
          el("span", { class: "choice__check", "aria-hidden": "true" }, icon("check", 14)),
        ),
      ),
    );

    const defaultLevel = levels.find((level) => level.id === "intermediate") || levels[0];
    const levelChoices = levels.map((level) =>
      el(
        "label",
        { class: "segment" },
        el("input", {
          class: "segment__input",
          type: "radio",
          name: "level",
          value: level.id,
          checked: level.id === defaultLevel?.id,
        }),
        el("span", { class: "segment__label", text: level.label }),
      ),
    );

    const subject = el("input", {
      class: "field__input",
      type: "text",
      name: "subject",
      maxlength: "160",
      placeholder: "Ej.: fracciones, la Revolución Francesa, derivadas…",
      autocomplete: "off",
      autofocus: true,
    });

    const error = el("p", { class: "form-error", role: "alert" });

    const form = el(
      "form",
      { class: "new-session", id: formId, novalidate: true },
      el(
        "fieldset",
        { class: "form-section" },
        el("legend", { class: "form-section__legend", text: "¿Cómo quieres aprender?" }),
        el("div", { class: "choice-grid" }, ...modalityChoices),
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
            "¿Sobre qué quieres aprender? ",
            el("span", { class: "field__optional", text: "Opcional" }),
          ),
          subject,
        ),
      ),
      el(
        "fieldset",
        { class: "form-section" },
        el("legend", { class: "form-section__legend", text: "¿Cuál es tu nivel?" }),
        el("div", { class: "segmented" }, ...levelChoices),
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
      {
        class: "btn btn--primary",
        type: "submit",
        form: formId,
      },
      "Empezar",
    );

    const dialog = createDialog({
      title: "Nueva conversación",
      description: "Elige el estilo y cuéntame qué quieres aprender.",
      body: form,
      footer: [cancel, submit],
      size: "md",
      onClose: () => resolve(created),
    });

    function setBusy(value) {
      busy = value;
      for (const control of form.querySelectorAll("input, button")) {
        control.disabled = value;
      }
      cancel.disabled = value;
      submit.disabled = value;
      submit.textContent = value ? "Creando…" : "Empezar";
      dialog.setDismissible(!value);
    }

    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      if (busy) {
        return;
      }

      const modality = form.querySelector('input[name="modality"]:checked')?.value;
      const level = form.querySelector('input[name="level"]:checked')?.value;
      if (!modality || !level) {
        error.textContent = "Elige una forma de aprender y un nivel.";
        return;
      }

      error.textContent = "";
      setBusy(true);

      const topic = subject.value.trim();
      const modalityTitle = cleanModalityTitle(
        modalities.find((item) => item.id === modality)?.title || "Conversación",
      );

      try {
        created = await onCreate({
          modalityId: modality,
          subject: topic || null,
          level,
          title: topic || modalityTitle,
        });
        dialog.close("created");
      } catch (failure) {
        error.textContent =
          failure?.message || "No pudimos crear la conversación. Inténtalo de nuevo.";
        setBusy(false);
        subject.focus();
      }
    });
  });
}
