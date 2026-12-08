// Barra lateral: sesiones (contenedores) y sus conversaciones.

import { clear, el } from "../core/dom.js";
import { formatWhen } from "../core/time.js";
import { createAppearancePicker } from "./appearance.js";
import { icon } from "./icons.js";

function cleanModalityTitle(title) {
  return String(title || "").replace(/\s*\([^)]*\)\s*$/, "");
}

function sortByDate(items) {
  return [...items].sort((a, b) => {
    const left = new Date(a.updatedAt).getTime() || 0;
    const right = new Date(b.updatedAt).getTime() || 0;
    return right - left;
  });
}

export function createSidebar({
  onSelectWorkspace,
  onSelectSession,
  onNewWorkspace,
  onNewChat,
  onRenameWorkspace,
  onDeleteWorkspace,
  onOpenSettings,
  onClose,
  onCollapse,
}) {
  const workspaceList = el("nav", {
    class: "workspace-list",
    "aria-label": "Sesiones de estudio",
  });
  const workspaceCount = el("span", { class: "sidebar__count" });

  const sessionList = el("nav", {
    class: "session-list",
    "aria-label": "Conversaciones de la sesión",
  });
  const sessionCount = el("span", { class: "sidebar__count" });

  const appearance = createAppearancePicker();

  const closeButton = el(
    "button",
    {
      class: "icon-btn sidebar__close",
      type: "button",
      "aria-label": "Cerrar menú",
      onclick: () => onClose?.(),
    },
    icon("x", 20),
  );

  const collapseButton = el(
    "button",
    {
      class: "icon-btn sidebar__collapse",
      type: "button",
      title: "Ocultar sesiones y conversaciones",
      "aria-label": "Ocultar sesiones y conversaciones",
      onclick: () => onCollapse?.(),
    },
    icon("chevronLeft", 18),
  );

  const brand = el(
    "div",
    { class: "brand" },
    el("span", { class: "brand__mark", "aria-hidden": "true" }, icon("book", 20)),
    el(
      "span",
      { class: "brand__text" },
      el("strong", { class: "brand__name", text: "Estudiar" }),
      el("small", { class: "brand__tagline", text: "Aprende a tu ritmo" }),
    ),
  );

  const newWorkspace = el(
    "button",
    { class: "new-chat", type: "button", onclick: () => onNewWorkspace?.() },
    el("span", { class: "new-chat__icon" }, icon("plus", 18)),
    el("span", { text: "Nueva sesión" }),
  );

  const newChat = el(
    "button",
    {
      class: "icon-btn sidebar__add",
      type: "button",
      title: "Nueva conversación en esta sesión",
      "aria-label": "Nueva conversación en esta sesión",
      onclick: () => onNewChat?.(),
    },
    icon("plus", 18),
  );

  const workspacesSection = el(
    "section",
    { class: "sidebar__section sidebar__section--workspaces" },
    el(
      "div",
      { class: "sidebar__section-head" },
      el("p", { class: "sidebar__label", text: "Sesiones" }),
      workspaceCount,
    ),
    workspaceList,
  );

  const sessionsSection = el(
    "section",
    { class: "sidebar__section" },
    el(
      "div",
      { class: "sidebar__section-head" },
      el("p", { class: "sidebar__label", text: "Conversaciones" }),
      el("div", { class: "sidebar__section-tools" }, sessionCount, newChat),
    ),
    sessionList,
  );

  const settings = el(
    "button",
    {
      class: "sidebar__settings",
      type: "button",
      onclick: () => onOpenSettings?.(),
    },
    el("span", { class: "sidebar__settings-icon" }, icon("sparkles", 18)),
    el(
      "span",
      { class: "sidebar__settings-text" },
      el("strong", { text: "Configuración" }),
      el("small", { text: "Global y de esta sesión" }),
    ),
  );

  const element = el(
    "aside",
    { class: "sidebar", "aria-label": "Tus sesiones y conversaciones" },
    el(
      "div",
      { class: "sidebar__head" },
      brand,
      el("div", { class: "sidebar__head-actions" }, collapseButton, closeButton),
    ),
    newWorkspace,
    workspacesSection,
    sessionsSection,
    el("div", { class: "sidebar__foot" }, settings, appearance.element),
  );

  let activeWorkspace = null;

  function update({
    workspaces = [],
    sessions = [],
    activeWorkspaceId = null,
    activeId = null,
  }) {
    activeWorkspace = activeWorkspaceId;
    const orderedWorkspaces = sortByDate(workspaces);
    workspaceCount.textContent = String(orderedWorkspaces.length);
    clear(workspaceList);

    if (orderedWorkspaces.length === 0) {
      workspaceList.append(
        el("p", {
          class: "session-list__empty",
          text: "Crea una sesión para agrupar tus conversaciones.",
        }),
      );
    }

    for (const workspace of orderedWorkspaces) {
      const active = workspace.id === activeWorkspaceId;
      const edit = el(
        "button",
        {
          class: "workspace-item__action",
          type: "button",
          title: "Cambiar nombre",
          "aria-label": `Cambiar nombre de ${workspace.title}`,
          onclick: (event) => {
            event.stopPropagation();
            onRenameWorkspace?.(workspace);
          },
        },
        icon("pencil", 14),
      );
      const remove = el(
        "button",
        {
          class: "workspace-item__action workspace-item__action--danger",
          type: "button",
          title: "Eliminar sesión",
          "aria-label": `Eliminar ${workspace.title}`,
          onclick: (event) => {
            event.stopPropagation();
            onDeleteWorkspace?.(workspace);
          },
        },
        icon("trash", 14),
      );

      workspaceList.append(
        el(
          "div",
          { class: `workspace-item${active ? " is-active" : ""}` },
          el(
            "button",
            {
              class: "workspace-item__main",
              type: "button",
              "aria-current": active ? "true" : null,
              onclick: () => onSelectWorkspace?.(workspace.id),
            },
            el("span", { class: "workspace-item__icon" }, icon("book", 15)),
            el(
              "span",
              { class: "workspace-item__text" },
              el("span", { class: "workspace-item__title", text: workspace.title }),
              el("span", {
                class: "workspace-item__meta",
                text: `${workspace.chatCount} ${workspace.chatCount === 1 ? "chat" : "chats"}`,
              }),
            ),
          ),
          el("div", { class: "workspace-item__actions" }, edit, remove),
        ),
      );
    }

    const chats = sortByDate(
      sessions.filter(
        (session) =>
          session.workspaceId === activeWorkspaceId && !session.parentSessionId,
      ),
    );
    sessionCount.textContent = String(chats.length);
    clear(sessionList);

    if (!activeWorkspaceId) {
      sessionList.append(
        el("p", {
          class: "session-list__empty",
          text: "Elige o crea una sesión para ver sus conversaciones.",
        }),
      );
      return;
    }

    if (chats.length === 0) {
      sessionList.append(
        el("p", {
          class: "session-list__empty",
          text: "Esta sesión aún no tiene conversaciones. Empieza una cuando quieras.",
        }),
      );
      return;
    }

    for (const session of chats) {
      const active = session.id === activeId;
      sessionList.append(
        el(
          "button",
          {
            class: `session-item${active ? " is-active" : ""}`,
            type: "button",
            "aria-current": active ? "page" : null,
            onclick: () => onSelectSession?.(session.id),
          },
          el("span", { class: "session-item__title", text: session.title }),
          el(
            "span",
            { class: "session-item__meta" },
            el("span", {
              class: "session-item__modality",
              text: cleanModalityTitle(session.modalityTitle),
            }),
            el("span", { class: "session-item__dot", "aria-hidden": "true", text: "·" }),
            el("span", { text: formatWhen(session.updatedAt) }),
          ),
        ),
      );
    }
  }

  return {
    element,
    update,
    isWorkspaceSelected: () => Boolean(activeWorkspace),
  };
}
