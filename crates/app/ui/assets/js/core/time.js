// Fechas en lenguaje natural para la lista de conversaciones.

const timeFormatter = new Intl.DateTimeFormat("es", {
  hour: "2-digit",
  minute: "2-digit",
});

const shortDateFormatter = new Intl.DateTimeFormat("es", {
  day: "numeric",
  month: "short",
});

const shortDateWithYearFormatter = new Intl.DateTimeFormat("es", {
  day: "numeric",
  month: "short",
  year: "numeric",
});

const weekdayFormatter = new Intl.DateTimeFormat("es", {
  weekday: "long",
});

function startOfDay(date) {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

function daysBetween(a, b) {
  const diff = startOfDay(a).getTime() - startOfDay(b).getTime();
  return Math.round(diff / 86_400_000);
}

export function formatWhen(isoDate) {
  const date = new Date(isoDate);
  if (Number.isNaN(date.getTime())) {
    return "";
  }

  const now = new Date();
  const days = daysBetween(now, date);

  if (days === 0) {
    const minutes = Math.floor((now.getTime() - date.getTime()) / 60_000);
    if (minutes < 1) {
      return "Ahora";
    }
    return `Hoy, ${timeFormatter.format(date)}`;
  }
  if (days === 1) {
    return "Ayer";
  }
  if (days > 1 && days < 7) {
    const weekday = weekdayFormatter.format(date);
    return weekday.charAt(0).toUpperCase() + weekday.slice(1);
  }
  if (date.getFullYear() === now.getFullYear()) {
    return shortDateFormatter.format(date);
  }
  return shortDateWithYearFormatter.format(date);
}

export function formatClock(isoDate) {
  const date = new Date(isoDate);
  return Number.isNaN(date.getTime()) ? "" : timeFormatter.format(date);
}
