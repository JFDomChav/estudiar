// Configuración global y local, y carga de métodos de estudio desde Markdown.

import { api } from "../core/api.js";
import { el } from "../core/dom.js";
import { createDialog } from "./dialog.js";
import { toast } from "./toast.js";
import { icon } from "./icons.js";

const STYLE_OPTIONS = [
  "Breve y directo",
  "Detallado y gradual",
  "Con ejemplos cotidianos",
  "Con ejercicios y preguntas",
  "Tipo examen",
];

const FIELD_DEFS = [
  {
    key: "behaviorPrompt",
    label: "Cómo quiero que responda",
    type: "textarea",
    placeholder:
      "Ej.: no me des la solución de inmediato; guíame con pistas y comprueba si lo entendí.",
  },
  {
    key: "responseStyle",
    label: "Estilo de respuesta",
    type: "text",
    list: "settings-style-options",
    placeholder: "Ej.: breve, con ejemplos, paso a paso…",
  },
  {
    key: "responseLanguage",
    label: "Idioma de las respuestas",
    type: "text",
    placeholder: "Ej.: español de España, inglés técnico…",
  },
  {
    key: "learnerProfileMarkdown",
    label: "Perfil del estudiante (Markdown)",
    type: "textarea",
    file: true,
    placeholder:
      "Pega aquí un Markdown con tus objetivos, temas, dificultades, tiempo disponible…",
  },
  {
    key: "temperature",
    label: "Temperatura",
    type: "number",
    min: "0",
    max: "2",
    step: "0.1",
    placeholder: "Vacío = la que use el método",
  },
  {
    key: "maxTokens",
    label: "Máximo de tokens por respuesta",
    type: "number",
    min: "1",
    step: "1",
    placeholder: "Vacío = sin límite propio",
  },
];

function fileName(path) {
  const parts = String(path || "").split(/[\\/]/);
  return parts[parts.length - 1] || String(path || "");
}

function readMarkdownFile(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ""));
    reader.onerror = () => reject(new Error("No se pudo leer el fichero."));
    reader.readAsText(file, "utf-8");
  });
}

function buildFields(scope, settings) {
  const nodes = {};
  const elements = [];

  for (const def of FIELD_DEFS) {
    const value = settings?.[def.key];
    let input;
    if (def.type === "textarea") {
      input = el("textarea", {
        class: "field__input field__input--textarea",
        rows: def.key === "learnerProfileMarkdown" ? "8" : "4",
        maxlength: def.key === "learnerProfileMarkdown" ? "120000" : "8000",
        placeholder: def.placeholder || "",
      });
      input.value = value ? String(value) : "";
    } else {
      input = el("input", {
        class: "field__input",
        type: def.type || "text",
        min: def.min,
        max: def.max,
        step: def.step,
        list: def.list,
        placeholder: def.placeholder || "",
        autocomplete: "off",
      });
      input.value =
        value === null || value === undefined ? "" : String(value);
    }

    let force = null;
    if (scope === "local") {
      force = el("input", {
        class: "settings-force__input",
        type: "checkbox",
        checked: Boolean(settings?.force?.[def.key]),
      });
    }

    const fieldChildren = [
      el(
        "span",
        { class: "field__label" },
        def.label,
        def.file
          ? el(
              "button",
              {
                class: "settings-file",
                type: "button",
                onclick: (event) => {
                  event.preventDefault();
                  event.stopPropagation();
                  fileInput.click();
                },
              },
              icon("clipboard", 14),
              el("span", { text: "Cargar Markdown" }),
            )
          : null,
      ),
      input,
    ];

    let fileInput = null;
    if (def.file) {
      fileInput = el("input", {
        class: "settings-file-input",
        type: "file",
        accept: ".md,.markdown,.txt,text/markdown,text/plain",
        hidden: true,
      });
      fileInput.addEventListener("change", async () => {
        const file = fileInput.files?.[0];
        if (!file) {
          return;
        }
        try {
          input.value = await readMarkdownFile(file);
        } catch (error) {
          toast(error.message, { type: "error" });
        } finally {
          fileInput.value = "";
        }
      });
      fieldChildren.push(fileInput);
    }

    if (force) {
      fieldChildren.push(
        el(
          "label",
          {
            class: "settings-force",
            title:
              "Si se activa, este campo local sustituye al global incluso cuando está vacío.",
          },
          force,
          el("span", {
            text: "Forzar sobre la global (aunque esté vacío)",
          }),
        ),
      );
    }

    nodes[def.key] = { input, force };
    elements.push(
      el(
        "label",
        { class: `field settings-field settings-field--${def.type}` },
        ...fieldChildren,
      ),
    );
  }

  return { nodes, elements };
}

function collect(scope, nodes) {
  const text = (key) => nodes[key].input.value.trim();
  const number = (key) => {
    const raw = nodes[key].input.value.trim();
    if (raw === "") {
      return null;
    }
    const parsed = Number(raw);
    return Number.isFinite(parsed) ? parsed : null;
  };
  const settings = {
    behaviorPrompt: text("behaviorPrompt"),
    responseStyle: text("responseStyle"),
    responseLanguage: text("responseLanguage"),
    learnerProfileMarkdown: text("learnerProfileMarkdown"),
    temperature: number("temperature"),
    maxTokens: number("maxTokens"),
  };
  if (scope === "local") {
    settings.force = {};
    for (const [key, node] of Object.entries(nodes)) {
      settings.force[key] = Boolean(node.force?.checked);
    }
  }
  return settings;
}

export async function openSettingsDialog({
  workspaceId = null,
  workspaceTitle = "",
  sessionId = null,
  sessionTitle = "",
  customModalities = [],
  onRefresh,
} = {}) {
  let bundle;
  try {
    bundle = await api.settings(workspaceId);
  } catch (error) {
    toast(error?.message || "No pudimos cargar la configuración.", {
      type: "error",
    });
    return { saved: false };
  }

  return new Promise((resolve) => {
    let saved = false;
    let scope = "global";
    let busy = false;

    const globalFields = buildFields("global", bundle.global);
    const localFields = buildFields("local", bundle.local);

    const styleList = el(
      "datalist",
      { id: "settings-style-options" },
      ...STYLE_OPTIONS.map((value) => el("option", { value })),
    );

    const globalSection = el(
      "div",
      { class: "settings-scope" },
      el("p", {
        class: "settings-note",
        text: "Se aplica a todas las sesiones, salvo que una sesión tenga un valor local.",
      }),
      ...globalFields.elements,
    );

    const localSection = el(
      "div",
      { class: "settings-scope", hidden: true },
      el("p", {
        class: "settings-note",
        text: workspaceTitle
          ? `Solo para «${workspaceTitle}». El valor local gana al global; marca «Forzar» para imponerlo incluso vacío.`
          : "Selecciona una sesión para poder guardar configuración local.",
      }),
      ...localFields.elements,
    );

    const localTab = el(
      "button",
      {
        class: "settings-tab",
        type: "button",
        onclick: () => setScope("local"),
        disabled: !workspaceId,
      },
      el("span", { text: "Local de la sesión" }),
    );
    const globalTab = el(
      "button",
      {
        class: "settings-tab is-active",
        type: "button",
        onclick: () => setScope("global"),
      },
      el("span", { text: "Global" }),
    );

    const methodError = el("p", { class: "form-error", role: "alert" });
    const methodList = el("div", { class: "settings-methods" });
    const methodInput = el("input", {
      class: "settings-file-input",
      type: "file",
      accept: ".md,.markdown,.txt,text/markdown,text/plain",
      hidden: true,
    });
    const methodButton = el(
      "button",
      {
        class: "btn btn--ghost settings-methods__add",
        type: "button",
        onclick: () => methodInput.click(),
      },
      icon("plus", 16),
      el("span", { text: "Cargar método desde Markdown" }),
    );

    methodInput.addEventListener("change", async () => {
      const file = methodInput.files?.[0];
      if (!file) {
        return;
      }
      methodError.textContent = "";
      try {
        const markdown = await readMarkdownFile(file);
        await api.createModality({ markdown, filename: file.name });
        const fresh = await onRefresh?.();
        renderMethods(fresh?.customModalities || []);
        toast("Método de estudio añadido.", { type: "success" });
      } catch (error) {
        methodError.textContent =
          error?.message || "No pudimos cargar el método de estudio.";
      } finally {
        methodInput.value = "";
      }
    });

    function renderMethods(customModalities = []) {
      methodList.replaceChildren();
      if (customModalities.length === 0) {
        methodList.append(
          el("p", {
            class: "settings-methods__empty",
            text: "Todavía no has cargado métodos propios. Aparecerán en el selector del chat.",
          }),
        );
        return;
      }
      for (const modality of customModalities) {
        const remove = el(
          "button",
          {
            class: "workspace-item__action workspace-item__action--danger",
            type: "button",
            title: "Eliminar método",
            "aria-label": `Eliminar ${modality.title}`,
            onclick: async () => {
              try {
                await api.deleteModality(modality.id);
                const fresh = await onRefresh?.();
                renderMethods(fresh?.customModalities || []);
                toast("Método eliminado.", { type: "success" });
              } catch (error) {
                methodError.textContent =
                  error?.message || "No pudimos eliminar el método.";
              }
            },
          },
          icon("trash", 14),
        );
        methodList.append(
          el(
            "div",
            { class: "settings-method" },
            el(
              "div",
              { class: "settings-method__text" },
              el("strong", { text: modality.title }),
              el("small", { text: modality.description }),
            ),
            remove,
          ),
        );
      }
    }

    const methodsSection = el(
      "section",
      { class: "settings-methods-section" },
      el(
        "div",
        { class: "settings-methods__head" },
        el(
          "div",
          {},
          el("p", { class: "form-section__legend", text: "Métodos de estudio" }),
          el("p", {
            class: "settings-note",
            text: "Sube un Markdown con instrucciones. Se podrá alternar con los métodos incluidos desde el chat.",
          }),
        ),
        methodButton,
      ),
      methodInput,
      methodList,
      methodError,
    );

    const libraryError = el("p", {
      class: "form-error settings-library-error",
      role: "alert",
    });
    const libraryList = el("div", { class: "settings-methods" });
    const librarySubject = el("input", {
      class: "field__input",
      type: "text",
      placeholder: "Materia para estos archivos (opcional)",
      autocomplete: "off",
    });
    const libraryPick = el(
      "button",
      {
        class: "btn btn--primary settings-library-pick",
        type: "button",
        onclick: () => pickLibraryFiles(),
      },
      icon("folderPlus", 16),
      el("span", { text: "Cargar archivos" }),
    );
    const libraryPath = el("input", {
      class: "field__input",
      type: "text",
      placeholder: "C:\\ruta\\a\\tus-apuntes.md",
      autocomplete: "off",
    });
    const libraryAdd = el(
      "button",
      {
        class: "btn btn--ghost",
        type: "button",
        onclick: async () => {
          libraryError.textContent = "";
          const path = libraryPath.value.trim();
          if (!path) {
            libraryError.textContent = "Escribe la ruta de un archivo.";
            return;
          }
          if (!workspaceId) {
            libraryError.textContent = "Selecciona una sesión antes de añadir documentos.";
            return;
          }
          libraryAdd.disabled = true;
          try {
            await api.addDocument(workspaceId, {
              path,
              subject: librarySubject.value.trim() || null,
              tags: [],
            });
            libraryPath.value = "";
            librarySubject.value = "";
            await renderLibrary();
            toast("Documento añadido a la biblioteca.", { type: "success" });
          } catch (error) {
            libraryError.textContent =
              error?.message || "No pudimos añadir el documento.";
          } finally {
            libraryAdd.disabled = !workspaceId;
          }
        },
      },
      icon("plus", 16),
      el("span", { text: "Añadir por ruta" }),
    );
    const libraryManual = el(
      "details",
      { class: "settings-library-manual" },
      el("summary", { text: "Añadir por ruta manualmente" }),
      el("div", { class: "settings-library-form" }, libraryPath, libraryAdd),
    );
    const libraryRefresh = el(
      "button",
      {
        class: "btn btn--ghost",
        type: "button",
        onclick: async () => {
          libraryError.textContent = "";
          if (!workspaceId) {
            libraryError.textContent = "Selecciona una sesión antes de comprobar la biblioteca.";
            return;
          }
          try {
            await api.refreshLibrary(workspaceId);
            await renderLibrary();
            toast("Biblioteca actualizada.", { type: "success" });
          } catch (error) {
            libraryError.textContent =
              error?.message || "No pudimos actualizar la biblioteca.";
          }
        },
      },
      el("span", { text: "Comprobar rutas" }),
    );

    async function pickLibraryFiles() {
      libraryError.textContent = "";
      if (!workspaceId) {
        libraryError.textContent = "Selecciona una sesión antes de añadir documentos.";
        return;
      }
      const label = libraryPick.querySelector("span");
      const original = label.textContent;
      libraryPick.disabled = true;
      label.textContent = "Abriendo selector…";
      try {
        const result = await api.pickDocuments(workspaceId, {
          subject: librarySubject.value.trim() || null,
          tags: [],
        });
        if (result.canceled) {
          return;
        }
        if (result.documents.length) {
          librarySubject.value = "";
        }
        await renderLibrary();
        const added = result.documents.length;
        const failed = result.failures.length;
        if (added && !failed) {
          toast(
            added === 1
              ? "Documento añadido a la biblioteca."
              : `${added} documentos añadidos a la biblioteca.`,
            { type: "success" },
          );
        } else if (added && failed) {
          toast(`${added} añadidos y ${failed} con problemas.`, {
            type: "error",
          });
        } else if (failed) {
          toast("No pudimos añadir los archivos elegidos.", { type: "error" });
        }
        if (failed) {
          libraryError.textContent = result.failures
            .map((failure) => `${fileName(failure.path)}: ${failure.message}`)
            .join("\n");
        }
      } catch (error) {
        libraryError.textContent =
          error?.message || "No pudimos abrir el selector de archivos.";
        libraryManual.open = true;
      } finally {
        label.textContent = original;
        libraryPick.disabled = !workspaceId;
      }
    }

    async function renderLibrary() {
      libraryList.replaceChildren();
      const disabled = !workspaceId;
      libraryPick.disabled = disabled;
      libraryAdd.disabled = disabled;
      libraryRefresh.disabled = disabled;
      libraryPath.disabled = disabled;
      librarySubject.disabled = disabled;
      if (disabled) {
        libraryList.append(
          el("p", {
            class: "settings-methods__empty",
            text: "Selecciona una sesión para ver y añadir documentos. La biblioteca pertenece a la sesión, no al chat.",
          }),
        );
        return;
      }
      const documents = await api.library(workspaceId);
      if (!documents.length) {
        libraryList.append(
          el("p", {
            class: "settings-methods__empty",
            text: "Todavía no hay documentos. Pulsa «Cargar archivos» para enlazar uno o varios .md o .txt; no se copia el archivo, solo se indexa por referencia.",
          }),
        );
        return;
      }
      for (const document of documents) {
        const missing = document.status === "missing";
        const remove = el(
          "button",
          {
            class: "workspace-item__action workspace-item__action--danger",
            type: "button",
            title: "Quitar del índice",
            "aria-label": `Quitar ${document.title}`,
            onclick: async () => {
              try {
                await api.deleteDocument(workspaceId, document.id);
                await renderLibrary();
                toast("Documento quitado del índice.", { type: "success" });
              } catch (error) {
                libraryError.textContent =
                  error?.message || "No pudimos quitar el documento.";
              }
            },
          },
          icon("trash", 14),
        );
        libraryList.append(
          el(
            "div",
            { class: "settings-method" },
            el(
              "div",
              { class: "settings-method__text" },
              el("strong", {
                text: `${document.title}${missing ? " · archivo no encontrado" : ""}`,
              }),
              el("small", {
                text: [
                  document.subject || "Sin materia",
                  `${document.chunkCount} fragmentos`,
                  document.sourcePath,
                ].join(" · "),
              }),
            ),
            remove,
          ),
        );
      }
    }

    const librarySection = el(
      "section",
      { class: "settings-methods-section" },
      el(
        "div",
        { class: "settings-methods__head" },
        el(
          "div",
          {},
          el("p", {
            class: "form-section__legend",
            text: `Biblioteca${workspaceTitle ? ` de «${workspaceTitle}»` : " de la sesión"}`,
          }),
          el("p", {
            class: "settings-note",
            text: "Los documentos pertenecen a esta sesión: todos sus chats pueden usarlos y borrar un chat no los elimina. Pulsa «Cargar archivos» para elegir uno o varios .md, .markdown o .txt. El contenido no se copia: se guarda una referencia y un índice de fragmentos.",
          }),
        ),
        libraryRefresh,
      ),
      el(
        "div",
        { class: "settings-library-picker" },
        libraryPick,
        librarySubject,
      ),
      el("p", {
        class: "settings-note settings-library-hint",
        text: "Puedes seleccionar varios archivos a la vez. Se enlazan desde su ubicación original: si los mueves o los borras, dejarán de estar disponibles.",
      }),
      libraryManual,
      libraryList,
      libraryError,
    );
    renderLibrary().catch((error) => {
      libraryError.textContent =
        error?.message || "No pudimos cargar la biblioteca.";
    });

    const memoryError = el("p", { class: "form-error", role: "alert" });
    const memoryList = el("div", { class: "settings-methods" });
    const memoryClear = el(
      "button",
      {
        class: "btn btn--ghost",
        type: "button",
        onclick: async () => {
          if (!sessionId) return;
          memoryError.textContent = "";
          try {
            await api.clearMemory(sessionId);
            await renderMemory();
            toast("Memoria de la conversación borrada.", { type: "success" });
          } catch (error) {
            memoryError.textContent =
              error?.message || "No pudimos borrar la memoria.";
          }
        },
      },
      el("span", { text: "Borrar memoria de esta conversación" }),
    );

    async function renderMemory() {
      memoryList.replaceChildren();
      if (!sessionId) {
        memoryClear.disabled = true;
        memoryList.append(
          el("p", {
            class: "settings-methods__empty",
            text: "Abre una conversación para ver su memoria.",
          }),
        );
        return;
      }
      memoryClear.disabled = false;
      const data = await api.memory(sessionId);
      if (data.summary?.summary) {
        memoryList.append(
          el(
            "div",
            { class: "settings-method" },
            el(
              "div",
              { class: "settings-method__text" },
              el("strong", { text: "Resumen de lo antiguo" }),
              el("small", { text: data.summary.summary }),
            ),
          ),
        );
      }
      for (const fact of data.facts || []) {
        memoryList.append(
          el(
            "div",
            { class: "settings-method" },
            el(
              "div",
              { class: "settings-method__text" },
              el("strong", { text: `${fact.kind}${fact.pinned ? " · fijado" : ""}` }),
              el("small", { text: fact.text }),
            ),
          ),
        );
      }
      if (!data.summary?.summary && !(data.facts || []).length) {
        memoryList.append(
          el("p", {
            class: "settings-methods__empty",
            text: "Todavía no hay resumen ni hechos. Se crearán al avanzar la conversación.",
          }),
        );
      }
    }

    const memorySection = el(
      "section",
      { class: "settings-methods-section" },
      el(
        "div",
        { class: "settings-methods__head" },
        el(
          "div",
          {},
          el("p", {
            class: "form-section__legend",
            text: `Memoria${sessionTitle ? ` de «${sessionTitle}»` : ""}`,
          }),
          el("p", {
            class: "settings-note",
            text: "Lo reciente se envía literal; lo antiguo se resume y se extraen hechos durables. Puedes borrar esta memoria sin borrar la conversación.",
          }),
        ),
        memoryClear,
      ),
      memoryList,
      memoryError,
    );
    renderMemory().catch((error) => {
      memoryError.textContent =
        error?.message || "No pudimos cargar la memoria.";
    });

    const body = el(
      "div",
      { class: "settings-body" },
      styleList,
      el("div", { class: "settings-tabs" }, globalTab, localTab),
      globalSection,
      localSection,
      methodsSection,
      librarySection,
      memorySection,
    );

    const cancel = el(
      "button",
      { class: "btn btn--ghost", type: "button", onclick: () => dialog.close("cancel") },
      "Cerrar",
    );
    const save = el(
      "button",
      { class: "btn btn--primary", type: "button", onclick: () => submit() },
      "Guardar configuración",
    );

    const dialog = createDialog({
      title: "Configuración",
      description:
        "Ajusta cómo responde el modelo. La configuración local de una sesión siempre gana a la global.",
      body,
      footer: [cancel, save],
      size: "lg",
      onClose: () => resolve({ saved }),
    });

    function setScope(next) {
      scope = next;
      globalTab.classList.toggle("is-active", next === "global");
      localTab.classList.toggle("is-active", next === "local");
      globalSection.hidden = next !== "global";
      localSection.hidden = next !== "local";
    }

    function setBusy(value) {
      busy = value;
      save.disabled = value;
      cancel.disabled = value;
      save.textContent = value ? "Guardando…" : "Guardar configuración";
      dialog.setDismissible(!value);
    }

    async function submit() {
      if (busy) {
        return;
      }
      setBusy(true);
      try {
        await api.saveGlobalSettings(collect("global", globalFields.nodes));
        if (workspaceId) {
          await api.saveLocalSettings(
            workspaceId,
            collect("local", localFields.nodes),
          );
        }
        saved = true;
        toast("Configuración guardada.", { type: "success" });
        dialog.close("saved");
      } catch (error) {
        toast(error?.message || "No pudimos guardar la configuración.", {
          type: "error",
        });
        setBusy(false);
      }
    }

    setScope("global");
    renderMethods(customModalities);
  });
}
