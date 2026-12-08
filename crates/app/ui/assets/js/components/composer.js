// Caja de escritura del chat, con selector sutil de método de estudio.

import { clear, el } from "../core/dom.js";
import { icon, modalityIcon } from "./icons.js";

function shortTitle(title) {
  return String(title || "").replace(/\s*\([^)]*\)\s*$/, "");
}

export function createComposer({
  onSend,
  onModalityChange,
  placeholder = "Escribe lo que quieras aprender…",
}) {
  const textarea = el("textarea", {
    class: "composer__input",
    rows: "1",
    placeholder,
    "aria-label": "Escribe tu mensaje",
    autocomplete: "off",
    spellcheck: "true",
  });

  const send = el(
    "button",
    {
      class: "composer__send",
      type: "submit",
      "aria-label": "Enviar mensaje",
      title: "Enviar (Enter)",
    },
    icon("arrowUp", 20),
  );

  const modalityIconNode = el("span", { class: "composer__mode-icon", "aria-hidden": "true" });
  const modalitySelect = el("select", {
    class: "composer__mode-select",
    "aria-label": "Método de estudio de esta conversación",
    title: "Método de estudio",
  });
  const modality = el(
    "label",
    { class: "composer__mode", title: "Cambiar el método de estudio de esta conversación" },
    modalityIconNode,
    modalitySelect,
    el("span", { class: "composer__mode-chevron", "aria-hidden": "true" }, icon("chevronDown", 13)),
  );

  const modeRow = el("div", { class: "composer__mode-row" }, modality);
  const row = el("div", { class: "composer__row" }, textarea, send);

  const form = el(
    "form",
    { class: "composer", novalidate: true },
    el("div", { class: "composer__field" }, modeRow, row),
  );

  const hint = el(
    "p",
    { class: "composer__hint" },
    el("span", { text: "Enter para enviar" }),
    el("span", { class: "composer__hint-dot", "aria-hidden": "true", text: "·" }),
    el("span", { text: "Shift + Enter para una línea nueva" }),
  );

  const area = el("div", { class: "composer-area" }, form, hint);

  let enabled = true;
  let currentModality = "";

  function resize() {
    textarea.style.height = "auto";
    textarea.style.height = `${Math.min(textarea.scrollHeight, 200)}px`;
  }

  function refresh() {
    const hasText = textarea.value.trim().length > 0;
    send.disabled = !enabled || !hasText;
    textarea.disabled = !enabled;
    modalitySelect.disabled = !enabled;
  }

  function updateModeIcon() {
    const selected = modalitySelect.selectedOptions?.[0];
    const id = selected?.value || currentModality;
    const title = shortTitle(selected?.dataset.title || selected?.textContent || "");
    modalityIconNode.replaceChildren(icon(modalityIcon(id), 14));
    modality.title = title
      ? `Método de estudio: ${title}`
      : "Método de estudio de esta conversación";
  }

  modeRow.hidden = true;

  function submit() {
    if (!enabled) {
      return;
    }
    const text = textarea.value.trim();
    if (!text) {
      return;
    }
    textarea.value = "";
    resize();
    refresh();
    onSend(text);
  }

  textarea.addEventListener("input", () => {
    resize();
    refresh();
  });

  textarea.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      submit();
    }
  });

  modalitySelect.addEventListener("change", () => {
    const next = modalitySelect.value;
    if (!next || next === currentModality) {
      updateModeIcon();
      return;
    }
    currentModality = next;
    updateModeIcon();
    onModalityChange?.(next);
  });

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    submit();
  });

  resize();
  refresh();

  return {
    element: area,
    focus() {
      if (enabled) {
        textarea.focus();
      }
    },
    setEnabled(value) {
      enabled = Boolean(value);
      refresh();
    },
    setValue(value) {
      textarea.value = value;
      resize();
      refresh();
      if (enabled) {
        textarea.focus();
        textarea.setSelectionRange(value.length, value.length);
      }
    },
    clear() {
      textarea.value = "";
      resize();
      refresh();
    },
    setModalities(modalities = [], selected = currentModality) {
      clear(modalitySelect);
      for (const item of modalities) {
        const option = el("option", {
          value: item.id,
          text: shortTitle(item.title),
        });
        option.dataset.title = item.title;
        modalitySelect.append(option);
      }
      currentModality = selected;
      if (selected) {
        modalitySelect.value = selected;
      }
      modeRow.hidden = modalities.length === 0;
      updateModeIcon();
    },
    setModality(id) {
      if (!id) {
        return;
      }
      currentModality = id;
      if (Array.from(modalitySelect.options).some((option) => option.value === id)) {
        modalitySelect.value = id;
      }
      updateModeIcon();
    },
    modality: () => currentModality,
  };
}
