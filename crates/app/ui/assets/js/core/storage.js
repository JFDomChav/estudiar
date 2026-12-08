// Acceso tolerante a localStorage (puede estar desactivado por el navegador).

const PREFIX = "estudiar.";

function keyOf(key) {
  return `${PREFIX}${key}`;
}

export function readString(key, fallback = null) {
  try {
    const value = window.localStorage.getItem(keyOf(key));
    return value === null ? fallback : value;
  } catch (error) {
    return fallback;
  }
}

export function writeString(key, value) {
  try {
    window.localStorage.setItem(keyOf(key), String(value));
  } catch (error) {
    // Sin almacenamiento: la preferencia dura solo esta sesión.
  }
}

export function readNumber(key, fallback) {
  const value = Number(readString(key, ""));
  return Number.isFinite(value) && value > 0 ? value : fallback;
}

export function writeNumber(key, value) {
  writeString(key, value);
}

export function remove(key) {
  try {
    window.localStorage.removeItem(keyOf(key));
  } catch (error) {
    // Sin almacenamiento.
  }
}
