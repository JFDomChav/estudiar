// Orquestación de la interfaz: sesiones, chats, forks y envío de mensajes.

import { api } from "./core/api.js";
import { el, mount } from "./core/dom.js";
import { createStore } from "./core/state.js";
import { readString, remove, writeString } from "./core/storage.js";
import { initTheme } from "./features/theme.js";
import { zoom } from "./features/zoom.js";
import { createSidebar } from "./components/sidebar.js";
import { createTopbar } from "./components/topbar.js";
import { icon } from "./components/icons.js";
import { confirmDialog, promptDialog } from "./components/dialog.js";
import { openNewSessionDialog } from "./components/newSessionDialog.js";
import { openWorkspaceDialog } from "./components/workspaceDialog.js";
import { openForkDialog } from "./components/forkDialog.js";
import { openSettingsDialog } from "./components/settingsDialog.js";
import { toast } from "./components/toast.js";
import { createChatView } from "./views/chat.js";
import { createUnlockView } from "./views/unlock.js";

const root = document.getElementById("app");
const TOPBAR_COLLAPSED_KEY = "topbarCollapsed";
const SIDEBAR_COLLAPSED_KEY = "sidebarCollapsed";

let store = null;
let chatView = null;
let sidebar = null;
let topbar = null;
let shell = null;
let backdrop = null;
let appControls = null;
let toggleSidebarButton = null;
let expandTopbarButton = null;
let openToken = 0;

export async function start() {
  initTheme();
  zoom.init();
  document.title = "Estudiar";

  try {
    const data = await api.bootstrap();
    if (data.locked) {
      showUnlock(data);
    } else {
      showWorkspace(data);
    }
  } catch (error) {
    showFatal(error);
  }
}

function showUnlock(data) {
  const view = createUnlockView({
    firstRun: data.firstRun,
    onUnlocked: async () => {
      const fresh = await api.bootstrap();
      showWorkspace(fresh);
    },
  });
  mount(root, view.element);
}

function showWorkspace(data) {
  store = createStore({
    workspaces: data.workspaces || [],
    sessions: data.sessions || [],
    tabs: [],
    activeWorkspaceId: null,
    activeId: null,
    bootstrap: data,
  });

  sidebar = createSidebar({
    onSelectWorkspace: (id) => selectWorkspace(id),
    onSelectSession: (id) => openSession(id),
    onNewWorkspace: () => newWorkspace(),
    onNewChat: () => newConversation(),
    onRenameWorkspace: (workspace) => renameWorkspace(workspace),
    onDeleteWorkspace: (workspace) => deleteWorkspace(workspace),
    onOpenSettings: () => openSettings(),
    onClose: () => setSidebarOpen(false),
    onCollapse: () => setSidebarCollapsed(true),
  });

  topbar = createTopbar({
    onRename: () => renameActive(),
    onDelete: () => deleteActive(),
    onToggleSidebar: () => toggleSidebar(),
    onCollapse: () => setTopbarCollapsed(true, { focus: true }),
  });

  chatView = createChatView({
    onSend: (text) => sendMessage(text),
    onNewConversation: () => newConversation(),
    onModalityChange: (id) => changeModality(id),
    onCite: (payload) => openFork(payload),
    onOpenTab: (id) => openSession(id),
  });

  backdrop = el("div", {
    class: "sidebar-backdrop",
    hidden: true,
    onclick: () => setSidebarOpen(false),
  });

  toggleSidebarButton = el(
    "button",
    {
      class: "icon-btn app-controls__btn",
      type: "button",
      "aria-label": "Mostrar u ocultar sesiones y conversaciones",
      title: "Sesiones y conversaciones",
      onclick: () => toggleSidebar(),
    },
    icon("menu", 18),
  );

  expandTopbarButton = el(
    "button",
    {
      class: "icon-btn app-controls__btn",
      type: "button",
      "aria-label": "Mostrar cabecera",
      title: "Mostrar cabecera",
      onclick: () => setTopbarCollapsed(false),
    },
    icon("chevronDown", 18),
  );

  appControls = el(
    "div",
    { class: "app-controls" },
    toggleSidebarButton,
    expandTopbarButton,
  );

  const main = el(
    "main",
    { class: "main" },
    topbar.element,
    appControls,
    chatView.element,
  );
  shell = el("div", { class: "app" }, sidebar.element, backdrop, main);
  shell.classList.toggle(
    "app--topbar-collapsed",
    readString(TOPBAR_COLLAPSED_KEY, "1") !== "0",
  );
  shell.classList.toggle(
    "app--sidebar-collapsed",
    readString(SIDEBAR_COLLAPSED_KEY, "0") === "1",
  );
  mount(root, shell);
  syncLayoutControls();

  chatView.setModalities(allModalities());

  store.subscribe((state) => {
    sidebar.update({
      workspaces: state.workspaces,
      sessions: state.sessions,
      activeWorkspaceId: state.activeWorkspaceId,
      activeId: state.activeId,
    });
    const active = state.sessions.find((session) => session.id === state.activeId);
    topbar.update({ session: active || null });
    chatView.updateSession(active || null);
    chatView.setTabs(state.tabs);
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && isSidebarOpen()) {
      setSidebarOpen(false);
    }
  });

  window.addEventListener("resize", () => {
    if (window.innerWidth > 860 && isSidebarOpen()) {
      setSidebarOpen(false);
    }
    syncLayoutControls();
  });

  const savedWorkspace = readString("lastWorkspace", "");
  const workspace =
    data.workspaces.find((item) => item.id === savedWorkspace) ||
    data.workspaces[0];

  if (workspace) {
    selectWorkspace(workspace.id, { initial: true });
  } else {
    chatView.welcome();
  }
}

function activeSession() {
  if (!store) {
    return null;
  }
  const state = store.get();
  return state.sessions.find((session) => session.id === state.activeId) || null;
}

function activeWorkspace() {
  if (!store) {
    return null;
  }
  const state = store.get();
  return (
    state.workspaces.find((workspace) => workspace.id === state.activeWorkspaceId) ||
    null
  );
}

function allModalities() {
  if (!store) {
    return [];
  }
  const bootstrap = store.get().bootstrap || {};
  return [...(bootstrap.modalities || []), ...(bootstrap.customModalities || [])];
}

function setSidebarOpen(open) {
  if (!shell || !backdrop) {
    return;
  }
  shell.classList.toggle("app--sidebar-open", open);
  backdrop.hidden = !open;
  syncLayoutControls();
}

function isSidebarOpen() {
  return Boolean(shell && shell.classList.contains("app--sidebar-open"));
}

function setSidebarCollapsed(collapsed, { persist = true } = {}) {
  if (!shell) {
    return;
  }
  shell.classList.toggle("app--sidebar-collapsed", collapsed);
  if (persist) {
    writeString(SIDEBAR_COLLAPSED_KEY, collapsed ? "1" : "0");
  }
  syncLayoutControls();
}

function isSidebarCollapsed() {
  return Boolean(
    shell && shell.classList.contains("app--sidebar-collapsed"),
  );
}

function setTopbarCollapsed(collapsed, { persist = true, focus = false } = {}) {
  if (!shell) {
    return;
  }
  shell.classList.toggle("app--topbar-collapsed", collapsed);
  if (persist) {
    writeString(TOPBAR_COLLAPSED_KEY, collapsed ? "1" : "0");
  }
  if (collapsed) {
    topbar?.closeMenu();
  }
  syncLayoutControls();
  if (collapsed && focus) {
    expandTopbarButton?.focus();
  }
}

function isTopbarCollapsed() {
  return Boolean(
    shell && shell.classList.contains("app--topbar-collapsed"),
  );
}

function toggleSidebar() {
  const mobile = window.innerWidth <= 860;
  if (mobile) {
    setSidebarOpen(!isSidebarOpen());
  } else {
    setSidebarCollapsed(!isSidebarCollapsed());
  }
}

function syncLayoutControls() {
  if (!shell) {
    return;
  }
  const mobile = window.innerWidth <= 860;
  const sidebarExpanded = mobile ? isSidebarOpen() : !isSidebarCollapsed();
  const label = sidebarExpanded
    ? "Ocultar sesiones y conversaciones"
    : "Mostrar sesiones y conversaciones";

  topbar?.setSidebarExpanded(sidebarExpanded);
  if (toggleSidebarButton) {
    toggleSidebarButton.setAttribute("aria-expanded", String(sidebarExpanded));
    toggleSidebarButton.setAttribute("aria-label", label);
    toggleSidebarButton.title = label;
  }
  if (appControls) {
    appControls.setAttribute("aria-hidden", isTopbarCollapsed() ? "false" : "true");
  }
}

async function refreshSessions({ quiet = false } = {}) {
  if (!store) {
    return;
  }
  try {
    const [sessions, workspaces] = await Promise.all([
      api.sessions(),
      api.workspaces(),
    ]);
    const state = store.get();
    store.set({ sessions, workspaces });
    if (state.activeId && !sessions.some((session) => session.id === state.activeId)) {
      store.set({ activeId: null, tabs: [] });
      chatView.welcome();
      return;
    }
    if (
      state.activeWorkspaceId &&
      !workspaces.some((workspace) => workspace.id === state.activeWorkspaceId)
    ) {
      store.set({ activeWorkspaceId: null, activeId: null, tabs: [] });
      chatView.welcome();
    }
  } catch (error) {
    if (!quiet) {
      toast(error?.message || "No pudimos actualizar tus conversaciones.", {
        type: "error",
      });
    }
  }
}

async function refreshBootstrap() {
  if (!store) {
    return null;
  }
  const fresh = await api.bootstrap();
  store.set({
    bootstrap: fresh,
    workspaces: fresh.workspaces || [],
    sessions: fresh.sessions || [],
  });
  chatView.setModalities(allModalities());
  return fresh;
}

async function selectWorkspace(id, { initial = false } = {}) {
  if (!store || !id) {
    return;
  }
  if (!initial && chatView?.isSending()) {
    toast("Espera a que termine la respuesta para cambiar de sesión.", {
      type: "info",
    });
    return;
  }

  const state = store.get();
  const workspace = state.workspaces.find((item) => item.id === id);
  if (!workspace) {
    return;
  }

  writeString("lastWorkspace", id);
  store.set({ activeWorkspaceId: id, activeId: null, tabs: [] });
  chatView.welcome();
  topbar.update({ session: null });
  setSidebarOpen(false);

  const chats = state.sessions
    .filter((session) => session.workspaceId === id && !session.parentSessionId)
    .sort(
      (a, b) =>
        (new Date(b.updatedAt).getTime() || 0) -
        (new Date(a.updatedAt).getTime() || 0),
    );

  const savedSession = readString("lastSession", "");
  const target =
    chats.find((session) => session.id === savedSession) || chats[0] || null;

  if (target) {
    await openSession(target.id);
  }
}

async function openSession(id) {
  if (!store || !id) {
    return;
  }
  if (chatView?.isSending() && id !== store.get().activeId) {
    toast("Espera a que termine la respuesta para cambiar de conversación.", {
      type: "info",
    });
    return;
  }

  const token = ++openToken;
  store.set({ activeId: id });
  writeString("lastSession", id);
  setSidebarOpen(false);
  chatView.loading();

  try {
    const detail = await api.session(id);
    if (token !== openToken) {
      return;
    }
    store.set((state) => ({
      activeWorkspaceId: detail.session.workspaceId,
      tabs: detail.tabs || [],
      sessions: state.sessions.some((session) => session.id === detail.session.id)
        ? state.sessions.map((session) =>
            session.id === detail.session.id ? detail.session : session,
          )
        : [detail.session, ...state.sessions],
    }));
    writeString("lastWorkspace", detail.session.workspaceId);
    chatView.setSession(detail.session, detail.messages, detail.tabs || []);
  } catch (error) {
    if (token !== openToken) {
      return;
    }
    toast(error?.message || "No pudimos abrir esa conversación.", { type: "error" });
    store.set({ activeId: null, tabs: [] });
    chatView.welcome();
  }
}

async function newWorkspace() {
  if (!store) {
    return;
  }
  const created = await openWorkspaceDialog({
    onCreate: (payload) => api.createWorkspace(payload),
  });
  if (!created) {
    return;
  }
  await refreshSessions({ quiet: true });
  await selectWorkspace(created.id);
}

async function renameWorkspace(workspace) {
  const title = await promptDialog({
    title: "Cambiar nombre de la sesión",
    label: "Nombre de la sesión",
    value: workspace.title,
    confirmLabel: "Guardar",
    maxLength: 80,
  });
  if (!title) {
    return;
  }
  try {
    await api.renameWorkspace(workspace.id, title);
    await refreshSessions({ quiet: true });
  } catch (error) {
    toast(error?.message || "No pudimos cambiar el nombre.", { type: "error" });
  }
}

async function deleteWorkspace(workspace) {
  const confirmed = await confirmDialog({
    title: "¿Eliminar esta sesión?",
    message: `Se borrarán «${workspace.title}» y todas sus conversaciones, incluidos los chats de dudas. Esta acción no se puede deshacer.`,
    confirmLabel: "Eliminar",
    cancelLabel: "Cancelar",
    danger: true,
  });
  if (!confirmed) {
    return;
  }
  try {
    await api.deleteWorkspace(workspace.id);
    if (readString("lastWorkspace", "") === workspace.id) {
      remove("lastWorkspace");
    }
    const state = store.get();
    if (state.activeWorkspaceId === workspace.id) {
      store.set({ activeWorkspaceId: null, activeId: null, tabs: [] });
      remove("lastSession");
      chatView.welcome();
    }
    await refreshSessions({ quiet: true });
    const next = store.get().workspaces[0];
    if (next) {
      await selectWorkspace(next.id);
    }
  } catch (error) {
    toast(error?.message || "No pudimos eliminar la sesión.", { type: "error" });
  }
}

async function newConversation() {
  if (!store) {
    return;
  }
  if (chatView?.isSending()) {
    toast("Espera a que termine la respuesta para empezar otra conversación.", {
      type: "info",
    });
    return;
  }

  const state = store.get();
  const workspaceId = state.activeWorkspaceId;
  if (!workspaceId) {
    toast("Crea o elige una sesión antes de empezar a conversar.", {
      type: "info",
    });
    return;
  }

  const created = await openNewSessionDialog({
    modalities: allModalities(),
    levels: state.bootstrap.levels,
    defaultModality: state.bootstrap.defaultModality,
    onCreate: (payload) => api.createSession({ ...payload, workspaceId }),
  });

  if (!created) {
    return;
  }

  await refreshSessions({ quiet: true });
  await openSession(created.id);
}

async function sendMessage(text) {
  if (!store || !chatView) {
    return;
  }
  const state = store.get();
  if (!state.activeId) {
    return;
  }

  const token = chatView.beginSend(text);
  if (!token) {
    return;
  }

  try {
    const result = await api.sendMessage(state.activeId, text);
    token.commit(result.messages || []);
    await refreshSessions({ quiet: true });
  } catch (error) {
    token.fail(text);
    toast(error?.message || "No pudimos enviar tu mensaje. Inténtalo de nuevo.", {
      type: "error",
    });
  }
}

async function changeModality(modalityId) {
  if (!store || !chatView) {
    return;
  }
  const state = store.get();
  if (!state.activeId) {
    return;
  }
  if (chatView.isSending()) {
    return;
  }

  try {
    await api.setModality(state.activeId, modalityId);
    const info = allModalities().find((modality) => modality.id === modalityId);
    store.set((current) => ({
      sessions: current.sessions.map((session) =>
        session.id === current.activeId
          ? {
              ...session,
              modalityId,
              modalityTitle: info?.title || modalityId,
            }
          : session,
      ),
    }));
  } catch (error) {
    toast(error?.message || "No pudimos cambiar el método de estudio.", {
      type: "error",
    });
    const session = activeSession();
    if (session) {
      chatView.updateSession(session);
    }
  }
}

function forkMessage(quote, note) {
  const lines = [];
  let quoted = quote.trim();
  if (quoted.length > 8000) {
    quoted = `${quoted.slice(0, 8000).trimEnd()}…`;
  }
  lines.push(
    "Estamos en un chat aparte para resolver una duda sobre la conversación principal.",
  );
  lines.push("");
  if (quoted) {
    lines.push("Fragmento citado:");
    for (const line of quoted.split("\n")) {
      lines.push(`> ${line}`);
    }
    lines.push("");
  }
  if (note.trim()) {
    lines.push("Mi duda:");
    lines.push(note.trim());
  } else {
    lines.push("Explícame este fragmento paso a paso.");
  }
  lines.push("");
  lines.push(
    "Resuelve solo esta duda, con pasos claros. No continúes el resto de la conversación.",
  );
  return lines.join("\n");
}

async function openFork({ quote = "", messageId = "" } = {}) {
  if (!store || !chatView) {
    return;
  }
  const state = store.get();
  if (!state.activeId) {
    return;
  }
  if (chatView.isSending()) {
    toast("Espera a que termine la respuesta para crear un chat de dudas.", {
      type: "info",
    });
    return;
  }

  const result = await openForkDialog({ quote, messageId });
  if (!result) {
    return;
  }

  const note = result.note.trim();
  const title = note
    ? `Duda: ${note.replace(/\s+/g, " ").slice(0, 52)}`
    : undefined;

  try {
    const fork = await api.forkSession(state.activeId, {
      messageId: result.messageId || null,
      quote: result.quote || "",
      title: title || null,
    });
    await refreshSessions({ quiet: true });
    await openSession(fork.id);
    if (note || result.quote) {
      await sendMessage(forkMessage(result.quote || "", note));
    }
  } catch (error) {
    toast(error?.message || "No pudimos crear el chat de dudas.", {
      type: "error",
    });
  }
}

async function renameActive() {
  const session = activeSession();
  if (!session) {
    return;
  }

  const title = await promptDialog({
    title: "Cambiar título",
    label: "Título de la conversación",
    value: session.title,
    confirmLabel: "Guardar",
    maxLength: 80,
  });
  if (!title) {
    return;
  }

  try {
    await api.renameSession(session.id, title);
    await refreshSessions({ quiet: true });
  } catch (error) {
    toast(error?.message || "No pudimos cambiar el título.", { type: "error" });
  }
}

async function deleteActive() {
  const session = activeSession();
  if (!session) {
    return;
  }

  const confirmed = await confirmDialog({
    title: session.parentSessionId
      ? "¿Eliminar este chat de dudas?"
      : "¿Eliminar esta conversación?",
    message: session.parentSessionId
      ? "Se borrará este chat de dudas y su historial. La conversación principal no cambiará."
      : "Se borrará para siempre, junto con todos sus mensajes y chats de dudas. Esta acción no se puede deshacer.",
    confirmLabel: "Eliminar",
    cancelLabel: "Cancelar",
    danger: true,
  });
  if (!confirmed) {
    return;
  }

  try {
    await api.deleteSession(session.id);
    remove("lastSession");
    store.set({ activeId: null, tabs: [] });
    await refreshSessions({ quiet: true });

    if (session.parentSessionId) {
      await openSession(session.parentSessionId);
      return;
    }

    const state = store.get();
    const chats = state.sessions
      .filter(
        (item) =>
          item.workspaceId === state.activeWorkspaceId && !item.parentSessionId,
      )
      .sort(
        (a, b) =>
          (new Date(b.updatedAt).getTime() || 0) -
          (new Date(a.updatedAt).getTime() || 0),
      );
    if (chats.length > 0) {
      await openSession(chats[0].id);
    } else {
      chatView.welcome();
    }
  } catch (error) {
    toast(error?.message || "No pudimos eliminar la conversación.", {
      type: "error",
    });
  }
}

async function openSettings() {
  const workspace = activeWorkspace();
  const session = activeSession();
  await openSettingsDialog({
    workspaceId: workspace?.id || null,
    workspaceTitle: workspace?.title || "",
    sessionId: session?.id || null,
    sessionTitle: session?.title || "",
    customModalities: store?.get().bootstrap?.customModalities || [],
    onRefresh: refreshBootstrap,
  });
}

function showFatal(error) {
  mount(
    root,
    el(
      "main",
      { class: "fatal" },
      el(
        "div",
        { class: "fatal__card" },
        el("h1", { text: "No pudimos cargar la aplicación" }),
        el("p", {
          text: "Cierra esta pestaña y vuelve a abrir Estudiar. Si el problema continúa, inténtalo de nuevo en unos minutos.",
        }),
        el(
          "button",
          {
            class: "btn btn--primary",
            type: "button",
            onclick: () => window.location.reload(),
          },
          "Reintentar",
        ),
      ),
    ),
  );
  if (error) {
    console.error(error);
  }
}
