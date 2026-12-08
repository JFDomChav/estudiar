// Vista de la conversación: pestañas de dudas, historial, aviso de espera y
// caja de escritura.

import { clear, el, raf } from "../core/dom.js";
import { createComposer } from "../components/composer.js";
import { createMessage, createTypingIndicator } from "../components/message.js";
import { createSelectionToolbar } from "../components/selection.js";
import { icon } from "../components/icons.js";

const NEAR_BOTTOM_PX = 160;

export function createChatView({
  onSend,
  onNewConversation,
  onModalityChange,
  onCite,
  onOpenTab,
}) {
  let currentSession = null;
  let sending = false;
  let modalities = [];

  const list = el("div", { class: "chat-list", "aria-label": "Conversación" });
  const container = el("div", { class: "chat-container" }, list);

  const scroller = el(
    "div",
    { class: "chat-scroll", id: "main", tabindex: "-1" },
    container,
  );

  const tabBar = el("nav", {
    class: "chat-tabs",
    "aria-label": "Conversaciones de esta sesión",
    hidden: true,
  });

  const scrollButton = el(
    "button",
    {
      class: "scroll-bottom",
      type: "button",
      "aria-label": "Ir al final de la conversación",
      title: "Ir al final",
      hidden: true,
      onclick: () => scrollToBottom("smooth"),
    },
    icon("arrowDown", 18),
  );

  const composer = createComposer({
    onSend: (text) => onSend?.(text),
    onModalityChange: (id) => onModalityChange?.(id),
  });

  const selection = createSelectionToolbar({
    container: list,
    onCite: (payload) => onCite?.(payload),
  });

  const element = el(
    "section",
    { class: "chat-view", "aria-label": "Conversación" },
    tabBar,
    scroller,
    scrollButton,
    composer.element,
  );

  function isNearBottom() {
    return (
      scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight <
      NEAR_BOTTOM_PX
    );
  }

  function updateScrollButton() {
    scrollButton.hidden = isNearBottom();
  }

  function scrollToBottom(behavior = "auto") {
    scroller.scrollTo({ top: scroller.scrollHeight, behavior });
  }

  function maybeScroll(shouldScroll, behavior = "smooth") {
    if (shouldScroll) {
      raf(() => scrollToBottom(behavior));
    }
  }

  scroller.addEventListener("scroll", updateScrollButton, { passive: true });

  function appendMessage(message, shouldScroll = true) {
    list.append(createMessage(message, { onCite }));
    maybeScroll(shouldScroll);
  }

  function renderTabs(tabs = [], activeId = null) {
    clear(tabBar);
    const visible = tabs.filter(Boolean);
    tabBar.hidden = visible.length <= 1;
    if (visible.length <= 1) {
      return;
    }

    for (const tab of visible) {
      const active = tab.id === activeId;
      const isFork = Boolean(tab.parentSessionId);
      const button = el(
        "button",
        {
          class: `chat-tab${active ? " is-active" : ""}${isFork ? " chat-tab--fork" : ""}`,
          type: "button",
          title: tab.title,
          "aria-current": active ? "page" : null,
          onclick: () => {
            if (!active) {
              onOpenTab?.(tab.id);
            }
          },
        },
        icon(isFork ? "chat" : "book", 14),
        el("span", { class: "chat-tab__label", text: tab.title }),
      );
      tabBar.append(button);
    }
  }

  function welcome() {
    currentSession = null;
    clear(list);
    renderTabs([]);
    list.append(
      el(
        "div",
        { class: "welcome" },
        el(
          "div",
          { class: "welcome__art", "aria-hidden": "true" },
          el("span", { class: "welcome__halo" }),
          el("span", { class: "welcome__mark" }, icon("book", 42)),
        ),
        el("h2", { class: "welcome__title", text: "¿Qué quieres aprender hoy?" }),
        el("p", {
          class: "welcome__text",
          text: "Elige una conversación o empieza una nueva. Te acompañaré paso a paso.",
        }),
        el(
          "button",
          {
            class: "btn btn--primary welcome__cta",
            type: "button",
            onclick: () => onNewConversation?.(),
          },
          icon("plus", 18),
          el("span", { text: "Empezar una conversación" }),
        ),
        el(
          "div",
          { class: "welcome__hints", "aria-hidden": "true" },
          el("span", { text: "Fórmulas" }),
          el("span", { text: "Código" }),
          el("span", { text: "A tu ritmo" }),
        ),
      ),
    );
    composer.element.hidden = true;
    scrollButton.hidden = true;
    scroller.scrollTop = 0;
  }

  function loading() {
    currentSession = null;
    clear(list);
    renderTabs([]);
    list.append(
      el(
        "div",
        { class: "chat-loading", role: "status" },
        el("span", { class: "spinner", "aria-hidden": "true" }),
        el("span", { text: "Cargando conversación…" }),
      ),
    );
    composer.element.hidden = true;
  }

  function setSession(session, messages = [], tabs = []) {
    currentSession = session;
    sending = false;
    clear(list);
    renderTabs(tabs, session.id);

    if (messages.length === 0) {
      list.append(
        el(
          "div",
          { class: "chat-empty" },
          el("p", {
            text: "Esta conversación aún no tiene mensajes. Escribe abajo para empezar.",
          }),
        ),
      );
    } else {
      for (const message of messages) {
        list.append(createMessage(message, { onCite }));
      }
    }

    composer.element.hidden = false;
    composer.setEnabled(true);
    composer.setModalities(modalities, session.modalityId);
    composer.focus();
    raf(() => {
      scrollToBottom("auto");
      updateScrollButton();
    });
  }

  function beginSend(text) {
    if (!currentSession || sending) {
      return null;
    }
    sending = true;
    composer.setEnabled(false);

    const optimistic = createMessage({
      id: "",
      role: "user",
      content: text,
      createdAt: new Date().toISOString(),
    });
    list.append(optimistic);

    const typing = createTypingIndicator();
    list.append(typing);
    maybeScroll(true, "smooth");
    updateScrollButton();

    function finish() {
      sending = false;
      composer.setEnabled(true);
      composer.focus();
    }

    return {
      commit(messages = []) {
        const stick = isNearBottom();
        optimistic.remove();
        typing.remove();
        for (const message of messages) {
          list.append(createMessage(message, { onCite }));
        }
        finish();
        maybeScroll(stick || messages.length > 0, "smooth");
      },
      fail(originalText) {
        optimistic.remove();
        typing.remove();
        finish();
        if (typeof originalText === "string") {
          composer.setValue(originalText);
        }
      },
    };
  }

  function updateSession(session) {
    if (currentSession && session && currentSession.id === session.id) {
      currentSession = session;
      composer.setModality(session.modalityId);
    }
  }

  function setTabs(tabs = []) {
    renderTabs(tabs, currentSession?.id || null);
  }

  return {
    element,
    welcome,
    loading,
    setSession,
    beginSend,
    updateSession,
    setTabs,
    setModalities(next = []) {
      modalities = next;
      composer.setModalities(modalities, currentSession?.modalityId);
    },
    focusComposer: () => composer.focus(),
    isSending: () => sending,
  };
}
