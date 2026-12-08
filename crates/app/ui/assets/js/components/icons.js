// Iconos de trazo, definidos en línea para no depender de ficheros externos.

const NS = "http://www.w3.org/2000/svg";

const ICONS = {
  book: [
    ["path", { d: "M4 19.5A2.5 2.5 0 0 1 6.5 17H20" }],
    [
      "path",
      { d: "M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2Z" },
    ],
    ["path", { d: "M9 7h6" }],
  ],
  plus: [
    ["path", { d: "M12 5v14" }],
    ["path", { d: "M5 12h14" }],
  ],
  menu: [
    ["path", { d: "M4 6h16" }],
    ["path", { d: "M4 12h16" }],
    ["path", { d: "M4 18h16" }],
  ],
  x: [
    ["path", { d: "M6 6l12 12" }],
    ["path", { d: "M18 6 6 18" }],
  ],
  trash: [
    ["path", { d: "M4 7h16" }],
    ["path", { d: "M10 11v6" }],
    ["path", { d: "M14 11v6" }],
    ["path", { d: "M6 7l1 13h10l1-13" }],
    ["path", { d: "M9 7V4h6v3" }],
  ],
  pencil: [
    ["path", { d: "M4 20h4L18 10a2.8 2.8 0 0 0-4-4L4 16v4Z" }],
    ["path", { d: "m13.5 6.5 4 4" }],
  ],
  more: [
    ["circle", { cx: "12", cy: "5", r: "1.3", fill: "currentColor", stroke: "none" }],
    ["circle", { cx: "12", cy: "12", r: "1.3", fill: "currentColor", stroke: "none" }],
    ["circle", { cx: "12", cy: "19", r: "1.3", fill: "currentColor", stroke: "none" }],
  ],
  arrowUp: [
    ["path", { d: "M12 19V5" }],
    ["path", { d: "m6 11 6-6 6 6" }],
  ],
  arrowDown: [
    ["path", { d: "M12 5v14" }],
    ["path", { d: "m6 13 6 6 6-6" }],
  ],
  copy: [
    ["rect", { x: "9", y: "9", width: "11", height: "11", rx: "2" }],
    ["path", { d: "M5 15V5a2 2 0 0 1 2-2h8" }],
  ],
  check: [["path", { d: "m5 12 5 5L20 7" }]],
  sun: [
    ["circle", { cx: "12", cy: "12", r: "4" }],
    ["path", { d: "M12 2v2" }],
    ["path", { d: "M12 20v2" }],
    ["path", { d: "M4.9 4.9l1.4 1.4" }],
    ["path", { d: "M17.7 17.7l1.4 1.4" }],
    ["path", { d: "M2 12h2" }],
    ["path", { d: "M20 12h2" }],
    ["path", { d: "M4.9 19.1l1.4-1.4" }],
    ["path", { d: "M17.7 6.3l1.4-1.4" }],
  ],
  minus: [["path", { d: "M5 12h14" }]],
  chevronDown: [["path", { d: "m6 9 6 6 6-6" }]],
  chevronUp: [["path", { d: "m18 15-6-6-6 6" }]],
  chevronLeft: [["path", { d: "m15 18-6-6 6-6" }]],
  graduation: [
    ["path", { d: "M22 10 12 5 2 10l10 5 10-5Z" }],
    ["path", { d: "M6 12v5c3 2 9 2 12 0v-5" }],
    ["path", { d: "M22 10v6" }],
  ],
  chat: [
    [
      "path",
      {
        d: "M21 11.5a8.4 8.4 0 0 1-8.5 8.5 9 9 0 0 1-4-1L3 20l1-4.5a8.5 8.5 0 1 1 17-4Z",
      },
    ],
  ],
  bulb: [
    ["path", { d: "M9 18h6" }],
    ["path", { d: "M10 22h4" }],
    [
      "path",
      {
        d: "M12 2a7 7 0 0 0-4 12.7c.6.5 1 1.3 1 2.1h6c0-.8.4-1.6 1-2.1A7 7 0 0 0 12 2Z",
      },
    ],
  ],
  clipboard: [
    ["rect", { x: "8", y: "2", width: "8", height: "4", rx: "1" }],
    [
      "path",
      {
        d: "M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2",
      },
    ],
    ["path", { d: "M9 12h6" }],
    ["path", { d: "M9 16h6" }],
  ],
  lock: [
    ["rect", { x: "4", y: "10", width: "16", height: "11", rx: "2" }],
    ["path", { d: "M8 10V7a4 4 0 0 1 8 0v3" }],
  ],
  eye: [
    ["path", { d: "M2 12s3.5-6 10-6 10 6 10 6-3.5 6-10 6S2 12 2 12Z" }],
    ["circle", { cx: "12", cy: "12", r: "3" }],
  ],
  eyeOff: [
    ["path", { d: "m3 3 18 18" }],
    ["path", { d: "M10.6 6.2A9.3 9.3 0 0 1 12 6c6.5 0 10 6 10 6a17 17 0 0 1-3 3.6" }],
    ["path", { d: "M6.5 7.5A17 17 0 0 0 2 12s3.5 6 10 6a9.8 9.8 0 0 0 4.3-1" }],
    ["path", { d: "M9.9 9.9a3 3 0 0 0 4.2 4.2" }],
  ],
  alert: [
    ["circle", { cx: "12", cy: "12", r: "9" }],
    ["path", { d: "M12 8v5" }],
    ["path", { d: "M12 16h.01" }],
  ],
  sparkles: [
    [
      "path",
      {
        d: "M12 3l1.8 4.7L18.5 9.5l-4.7 1.8L12 16l-1.8-4.7L5.5 9.5l4.7-1.8L12 3Z",
      },
    ],
    ["path", { d: "M19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8L19 15Z" }],
  ],
  refresh: [
    ["path", { d: "M20 11a8 8 0 0 0-14.3-4.3L4 9" }],
    ["path", { d: "M4 5v4h4" }],
    ["path", { d: "M4 13a8 8 0 0 0 14.3 4.3L20 15" }],
    ["path", { d: "M20 19v-4h-4" }],
  ],
  folderPlus: [
    [
      "path",
      {
        d: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z",
      },
    ],
    ["path", { d: "M12 11v6" }],
    ["path", { d: "M9 14h6" }],
  ],
};

export function icon(name, size = 20, className = "icon") {
  const spec = ICONS[name] || ICONS.sparkles;
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.8");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  if (className) {
    svg.setAttribute("class", className);
  }

  for (const [tag, attrs] of spec) {
    const child = document.createElementNS(NS, tag);
    for (const [key, value] of Object.entries(attrs)) {
      child.setAttribute(key, String(value));
    }
    svg.append(child);
  }

  return svg;
}

export function modalityIcon(id) {
  switch (id) {
    case "pedagogia":
      return "graduation";
    case "socratica":
      return "chat";
    case "feynman":
      return "bulb";
    case "examen":
      return "clipboard";
    default:
      return "sparkles";
  }
}
