// Pantalla de apertura: crear o introducir la contraseña.

import { api } from "../core/api.js";
import { el } from "../core/dom.js";
import { icon } from "../components/icons.js";

function passwordField({
  label,
  name,
  autocomplete,
  autofocus = false,
  placeholder,
}) {
  const input = el("input", {
    class: "field__input password-field__input",
    type: "password",
    name,
    autocomplete,
    placeholder,
    autofocus,
    spellcheck: "false",
    autocapitalize: "off",
  });

  const toggle = el(
    "button",
    {
      class: "password-field__toggle",
      type: "button",
      "aria-label": "Mostrar contraseña",
      title: "Mostrar contraseña",
    },
    icon("eye", 18),
  );

  let visible = false;
  toggle.addEventListener("click", () => {
    visible = !visible;
    input.type = visible ? "text" : "password";
    toggle.replaceChildren(icon(visible ? "eyeOff" : "eye", 18));
    toggle.setAttribute(
      "aria-label",
      visible ? "Ocultar contraseña" : "Mostrar contraseña",
    );
    toggle.title = visible ? "Ocultar contraseña" : "Mostrar contraseña";
    input.focus();
  });

  const wrapper = el(
    "label",
    { class: "field" },
    el("span", { class: "field__label", text: label }),
    el("span", { class: "password-field" }, input, toggle),
  );

  return { wrapper, input };
}

export function createUnlockView({ firstRun, onUnlocked }) {
  const title = firstRun ? "Crea tu contraseña" : "Bienvenido de nuevo";
  const subtitle = firstRun
    ? "Protege tus conversaciones. Elígela con calma y guárdala en un lugar seguro."
    : "Escribe tu contraseña para continuar donde lo dejaste.";

  const password = passwordField({
    label: "Contraseña",
    name: "password",
    autocomplete: firstRun ? "new-password" : "current-password",
    autofocus: true,
    placeholder: firstRun ? "Al menos 8 caracteres" : "Tu contraseña",
  });

  const confirmation = firstRun
    ? passwordField({
        label: "Repite la contraseña",
        name: "confirmation",
        autocomplete: "new-password",
        placeholder: "Vuelve a escribirla",
      })
    : null;

  const error = el("p", { class: "form-error", role: "alert" });
  const submit = el(
    "button",
    { class: "btn btn--primary unlock__submit", type: "submit" },
    firstRun ? "Empezar" : "Entrar",
  );

  // Campo oculto que ayuda a los gestores de contraseñas a asociar la
  // contraseña con la aplicación (no se muestra ni se envía).
  const username = el("input", {
    class: "sr-only",
    type: "text",
    name: "username",
    autocomplete: "username",
    value: "estudiar",
    tabindex: "-1",
    "aria-hidden": "true",
  });

  const form = el(
    "form",
    { class: "unlock__form", novalidate: true },
    username,
    password.wrapper,
    confirmation ? confirmation.wrapper : null,
    error,
    submit,
  );

  const note = firstRun
    ? el(
        "p",
        { class: "unlock__note" },
        icon("lock", 15),
        el("span", {
          text: "Si olvidas la contraseña, no podremos recuperar tus conversaciones.",
        }),
      )
    : el(
        "p",
        { class: "unlock__note" },
        icon("lock", 15),
        el("span", { text: "Solo tú puedes abrir tus conversaciones." }),
      );

  const card = el(
    "section",
    { class: "unlock__card", "aria-labelledby": "unlock-title" },
    el(
      "div",
      { class: "unlock__card-head" },
      el("span", { class: "unlock__badge", "aria-hidden": "true" }, icon("lock", 20)),
      el("h1", { class: "unlock__title", id: "unlock-title", text: title }),
      el("p", { class: "unlock__subtitle", text: subtitle }),
    ),
    form,
    note,
  );

  const brand = el(
    "div",
    { class: "unlock__brand" },
    el("span", { class: "unlock__brand-mark", "aria-hidden": "true" }, icon("book", 26)),
    el(
      "span",
      { class: "unlock__brand-text" },
      el("strong", { text: "Estudiar" }),
      el("small", { text: "Aprende a tu ritmo, con calma." }),
    ),
  );

  const element = el(
    "main",
    { class: "unlock" },
    el("div", { class: "unlock__glow", "aria-hidden": "true" }),
    el("div", { class: "unlock__content" }, brand, card),
  );

  let busy = false;

  function setBusy(value) {
    busy = value;
    password.input.disabled = value;
    if (confirmation) {
      confirmation.input.disabled = value;
    }
    submit.disabled = value;
    submit.textContent = value
      ? firstRun
        ? "Preparando…"
        : "Abriendo…"
      : firstRun
        ? "Empezar"
        : "Entrar";
    element.classList.toggle("is-busy", value);
  }

  function showError(message) {
    error.textContent = message;
  }

  form.addEventListener("input", () => {
    if (error.textContent) {
      error.textContent = "";
    }
  });

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (busy) {
      return;
    }

    const value = password.input.value;
    if (!value) {
      showError("Escribe tu contraseña.");
      password.input.focus();
      return;
    }
    if (firstRun && value.trim().length < 8) {
      showError("Usa al menos 8 caracteres.");
      password.input.focus();
      return;
    }
    if (firstRun && confirmation && confirmation.input.value !== value) {
      showError("Las contraseñas no coinciden.");
      confirmation.input.focus();
      return;
    }

    setBusy(true);
    try {
      await api.unlock(value);
      await onUnlocked();
    } catch (failure) {
      setBusy(false);
      showError(
        failure?.message || "No pudimos abrir tu espacio. Inténtalo de nuevo.",
      );
      password.input.focus();
      password.input.select();
    }
  });

  window.requestAnimationFrame(() => password.input.focus());

  return { element };
}
