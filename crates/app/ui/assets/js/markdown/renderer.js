// Markdown de las respuestas: texto, fórmulas LaTeX y bloques de código.
//
// El HTML se limpia con DOMPurify antes de insertarlo. KaTeX y highlight.js se
// aplican después, sobre nodos ya seguros.
//
// Además del renderizado, este módulo sabe reconstruir Markdown a partir de una
// selección del navegador. Así, cuando se cita un fragmento con fórmulas,
// tablas o código, el modelo recibe LaTeX y Markdown legibles en lugar del
// texto aplanado que el navegador copiaría por defecto.

import { el } from "../core/dom.js";
import { icon } from "../components/icons.js";

const marked = window.marked;
const DOMPurify = window.DOMPurify;
const katex = window.katex;
const renderMathInElement = window.renderMathInElement;
const hljs = window.hljs;

const PURIFY_OPTIONS = {
  USE_PROFILES: { html: true },
  FORBID_TAGS: [
    "style",
    "form",
    "input",
    "button",
    "textarea",
    "select",
    "option",
    "iframe",
    "object",
    "embed",
    "video",
    "audio",
    "canvas",
    "svg",
  ],
  FORBID_ATTR: ["style"],
};

const LANGUAGE_LABELS = {
  js: "JavaScript",
  javascript: "JavaScript",
  ts: "TypeScript",
  typescript: "TypeScript",
  py: "Python",
  python: "Python",
  rs: "Rust",
  rust: "Rust",
  sh: "Terminal",
  bash: "Terminal",
  shell: "Terminal",
  zsh: "Terminal",
  powershell: "PowerShell",
  ps1: "PowerShell",
  html: "HTML",
  css: "CSS",
  json: "JSON",
  sql: "SQL",
  cpp: "C++",
  c: "C",
  csharp: "C#",
  cs: "C#",
  java: "Java",
  go: "Go",
  kotlin: "Kotlin",
  swift: "Swift",
  php: "PHP",
  ruby: "Ruby",
  md: "Markdown",
  markdown: "Markdown",
  yml: "YAML",
  yaml: "YAML",
  txt: "Texto",
  text: "Texto",
  plaintext: "Texto",
};

function languageLabel(language) {
  if (!language) {
    return "Código";
  }
  return (
    LANGUAGE_LABELS[language.toLowerCase()] ||
    language.charAt(0).toUpperCase() + language.slice(1)
  );
}

// Convierte \(...\) y \[...\] en $...$ y $$...$$ fuera de los bloques de código,
// porque Markdown se come la barra invertida de esos delimitadores.
function normalizeMathDelimiters(markdown) {
  const pieces = markdown.split(/(```[\s\S]*?```|`[^`\n]*`)/g);
  return pieces
    .map((piece, index) => {
      if (index % 2 === 1) {
        return piece;
      }
      return piece
        .replace(/\\\[([\s\S]+?)\\\]/g, "$$$$$1$$$$")
        .replace(/\\\(([\s\S]+?)\\\)/g, "$$$1$$");
    })
    .join("");
}

function renderMath(container) {
  if (!katex || typeof renderMathInElement !== "function") {
    return;
  }
  try {
    renderMathInElement(container, {
      delimiters: [
        { left: "$$", right: "$$", display: true },
        { left: "\\[", right: "\\]", display: true },
        { left: "\\(", right: "\\)", display: false },
        { left: "$", right: "$", display: false },
      ],
      throwOnError: false,
      errorColor: "#b42318",
      strict: "ignore",
      ignoredTags: ["pre", "code", "script", "style", "textarea", "option"],
    });
  } catch (error) {
    // Una fórmula concreta no debe romper el resto del mensaje.
  }
}

export async function copyToClipboard(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch (error) {
    try {
      const area = el("textarea", { class: "clipboard-fallback" });
      area.value = text;
      document.body.append(area);
      area.select();
      const ok = document.execCommand("copy");
      area.remove();
      return ok;
    } catch (fallbackError) {
      return false;
    }
  }
}

function wireCopyButton(button, getText, labelNode) {
  button.addEventListener("click", async () => {
    const ok = await copyToClipboard(getText());
    button.classList.toggle("is-copied", ok);
    if (labelNode) {
      const original = labelNode.dataset.original || labelNode.textContent;
      labelNode.dataset.original = original;
      labelNode.textContent = ok ? "Copiado" : "No se pudo";
      window.setTimeout(() => {
        labelNode.textContent = original;
        button.classList.remove("is-copied");
      }, 1600);
    }
  });
}

function enhanceCodeBlocks(container) {
  const blocks = container.querySelectorAll("pre > code");
  for (const code of blocks) {
    const pre = code.parentElement;
    if (!pre || pre.closest(".code-block")) {
      continue;
    }

    let language = "";
    for (const className of code.classList) {
      if (className.startsWith("language-")) {
        language = className.slice("language-".length);
      }
    }

    if (language && hljs && !hljs.getLanguage(language)) {
      code.removeAttribute("class");
      language = "";
    }

    if (hljs) {
      try {
        hljs.highlightElement(code);
      } catch (error) {
        // Si una detección falla, se muestra el código sin colores.
      }
    }

    const label = el("span", {
      class: "code-block__lang",
      text: languageLabel(language),
    });

    const copyLabel = el("span", { text: "Copiar" });
    const copyButton = el(
      "button",
      {
        class: "code-block__copy",
        type: "button",
        "aria-label": "Copiar código",
      },
      icon("copy", 15),
      copyLabel,
    );
    wireCopyButton(copyButton, () => code.textContent || "", copyLabel);

    const head = el("div", { class: "code-block__head" }, label, copyButton);
    const wrapper = el("div", { class: "code-block" }, head);
    // Primero se coloca el contenedor en el lugar del bloque y solo después se
    // mueve el código dentro; al revés, `<pre>` ya no tendría padre original.
    pre.replaceWith(wrapper);
    wrapper.append(pre);
  }
}

/// LaTeX original de un nodo KaTeX, si lo conserva.
export function katexSource(node) {
  const annotation = node.querySelector('annotation[encoding="application/x-tex"]');
  return annotation ? annotation.textContent.trim() : "";
}

function enhanceMath(container) {
  for (const display of container.querySelectorAll(".katex-display")) {
    if (display.closest(".math-block")) {
      continue;
    }
    for (const inner of display.querySelectorAll(".katex")) {
      inner.dataset.display = "true";
    }
    const tex = katexSource(display);
    const copyLabel = el("span", { text: "LaTeX" });
    const copy = el(
      "button",
      {
        class: "math-block__copy",
        type: "button",
        title: "Copiar LaTeX",
        "aria-label": "Copiar fórmula como LaTeX",
      },
      icon("copy", 14),
      copyLabel,
    );
    wireCopyButton(copy, () => tex, copyLabel);
    const block = el("div", { class: "math-block" });
    display.replaceWith(block);
    block.append(display, copy);
  }
}

/// Convierte una tabla HTML en una tabla Markdown.
export function tableToMarkdown(table) {
  const rows = Array.from(table.querySelectorAll("tr"));
  if (rows.length === 0) {
    return "";
  }

  const body = rows.map((row) =>
    Array.from(row.querySelectorAll("th, td")).map((cell) => {
      const text = childrenToMarkdown(cell)
        .replace(/\s+/g, " ")
        .replace(/\|/g, "\\|")
        .trim();
      return text || " ";
    }),
  );

  const columns = Math.max(...body.map((row) => row.length), 1);
  const normalized = body.map((row) => {
    const copy = [...row];
    while (copy.length < columns) {
      copy.push(" ");
    }
    return copy;
  });

  const header = normalized[0];
  const separator = header.map(() => "---");
  const lines = [
    `| ${header.join(" | ")} |`,
    `| ${separator.join(" | ")} |`,
    ...normalized
      .slice(1)
      .map((row) => `| ${row.join(" | ")} |`),
  ];
  return lines.join("\n");
}

function enhanceTables(container) {
  for (const table of container.querySelectorAll("table")) {
    if (table.closest(".table-block")) {
      continue;
    }
    const label = el("span", {
      class: "table-block__label",
      text: "Tabla",
    });
    const copyLabel = el("span", { text: "Copiar Markdown" });
    const copy = el(
      "button",
      {
        class: "table-block__copy",
        type: "button",
        "aria-label": "Copiar tabla como Markdown",
      },
      icon("copy", 14),
      copyLabel,
    );
    wireCopyButton(copy, () => tableToMarkdown(table), copyLabel);

    const wrap = el("div", { class: "table-wrap" });
    const block = el(
      "div",
      { class: "table-block" },
      el("div", { class: "table-block__head" }, label, copy),
      wrap,
    );
    table.replaceWith(block);
    wrap.append(table);
  }
}

function enhanceLinks(container) {
  for (const link of container.querySelectorAll("a[href]")) {
    link.setAttribute("target", "_blank");
    link.setAttribute("rel", "noopener noreferrer nofollow");
  }
}

export function renderMarkdown(markdown) {
  const container = el("div", { class: "prose" });
  const source = String(markdown ?? "");

  if (!marked) {
    container.textContent = source;
    return container;
  }

  let html = "";
  try {
    html = marked.parse(normalizeMathDelimiters(source), {
      gfm: true,
      breaks: true,
    });
  } catch (error) {
    container.textContent = source;
    return container;
  }

  const clean = DOMPurify ? DOMPurify.sanitize(html, PURIFY_OPTIONS) : "";
  container.innerHTML = clean;

  renderMath(container);
  enhanceCodeBlocks(container);
  enhanceTables(container);
  enhanceMath(container);
  enhanceLinks(container);

  return container;
}

// ---------------------------------------------------------------------------
// Reconstrucción de Markdown a partir de una selección
// ---------------------------------------------------------------------------

function childrenToMarkdown(node) {
  return Array.from(node.childNodes).map(nodeToMarkdown).join("");
}

function nodeToMarkdown(node) {
  if (node.nodeType === Node.TEXT_NODE) {
    return node.nodeValue || "";
  }
  if (node.nodeType !== Node.ELEMENT_NODE) {
    return "";
  }

  if (node.classList && node.classList.contains("katex")) {
    const tex = katexSource(node);
    if (!tex) {
      return node.textContent || "";
    }
    const display =
      node.dataset?.display === "true" ||
      node.classList.contains("katex-display") ||
      Boolean(node.closest(".katex-display"));
    return display ? `\n\n$$${tex}$$\n\n` : `$${tex}$`;
  }

  const tag = node.tagName.toLowerCase();
  const children = childrenToMarkdown(node);

  switch (tag) {
    case "pre": {
      const code = node.querySelector("code") || node;
      let language = "";
      for (const className of code.classList || []) {
        if (className.startsWith("language-")) {
          language = className.slice("language-".length);
        }
      }
      return `\n\n\`\`\`${language}\n${code.textContent || ""}\n\`\`\`\n\n`;
    }
    case "code":
      return `\`${(node.textContent || "").replace(/`/g, "\\`")}\``;
    case "table":
      return `\n\n${tableToMarkdown(node)}\n\n`;
    case "br":
      return "\n";
    case "hr":
      return "\n\n---\n\n";
    case "li":
      return `- ${children.trim()}\n`;
    case "ul":
    case "ol":
      return `${children}\n`;
    case "h1":
    case "h2":
    case "h3":
    case "h4":
    case "h5":
    case "h6": {
      const level = Number(tag.slice(1));
      return `\n\n${"#".repeat(level)} ${children.trim()}\n\n`;
    }
    case "strong":
    case "b":
      return `**${children}**`;
    case "em":
    case "i":
      return `*${children}*`;
    case "del":
    case "s":
      return `~~${children}~~`;
    case "blockquote":
      return `\n\n${children
        .trim()
        .split("\n")
        .map((line) => `> ${line}`)
        .join("\n")}\n\n`;
    case "a": {
      const href = node.getAttribute("href") || "";
      if (!href) {
        return children;
      }
      return `[${children.trim() || href}](${href})`;
    }
    case "img": {
      const alt = node.getAttribute("alt") || "";
      const src = node.getAttribute("src") || "";
      return src ? `![${alt}](${src})` : "";
    }
    case "p":
    case "div":
    case "section":
    case "article":
    case "header":
    case "footer":
    case "details":
    case "summary":
      return `${children}\n\n`;
    default:
      return children;
  }
}

function tidyMarkdown(text) {
  return String(text)
    .replace(/\r\n/g, "\n")
    .replace(/[ \t]+\n/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

/// Markdown del fragmento seleccionado, o cadena vacía si no hay selección.
export function selectionToMarkdown(selection, root = null) {
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) {
    return "";
  }
  const range = selection.getRangeAt(0);
  if (root) {
    const startInside = root.contains(range.startContainer);
    const endInside = root.contains(range.endContainer);
    if (!startInside && !endInside) {
      return "";
    }
  }

  // Si la selección cae por completo dentro de una fórmula, el fragmento
  // clonado no incluye el nodo `.katex` exterior. Se detecta antes de clonar.
  const elementOf = (node) =>
    node.nodeType === Node.ELEMENT_NODE ? node : node.parentElement;
  const startKatex = elementOf(range.startContainer)?.closest(".katex");
  const endKatex = elementOf(range.endContainer)?.closest(".katex");
  if (startKatex && startKatex === endKatex) {
    const tex = katexSource(startKatex);
    if (tex) {
      const display =
        startKatex.dataset?.display === "true" ||
        startKatex.classList.contains("katex-display") ||
        Boolean(startKatex.closest(".katex-display"));
      return display ? `$$${tex}$$` : `$${tex}$`;
    }
  }

  const fragment = range.cloneContents();
  const container = el("div");
  container.append(fragment);
  return tidyMarkdown(childrenToMarkdown(container));
}
