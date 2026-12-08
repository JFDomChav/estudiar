// Aplica el tema y el tamaño de texto antes de pintar, para evitar destellos.
(function () {
  try {
    var theme = window.localStorage.getItem("estudiar.theme") || "light";
    document.documentElement.setAttribute("data-theme", theme);

    var scale = Number(window.localStorage.getItem("estudiar.zoom"));
    if (!scale || Number.isNaN(scale)) {
      scale = 1;
    }
    document.documentElement.style.setProperty("--ui-scale", String(scale));
  } catch (error) {
    // El almacenamiento local puede estar desactivado; se usan los valores por
    // defecto sin interrumpir la carga.
  }
})();
