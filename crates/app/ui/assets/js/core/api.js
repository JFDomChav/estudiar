// Cliente de la API local.

export class ApiError extends Error {
  constructor(message, status = 0) {
    super(message);
    this.name = "ApiError";
    this.status = status;
  }
}

async function request(path, { method = "GET", body } = {}) {
  const options = {
    method,
    headers: { Accept: "application/json" },
    credentials: "same-origin",
  };

  if (body !== undefined) {
    options.headers["Content-Type"] = "application/json";
    options.body = JSON.stringify(body);
  }

  let response;
  try {
    response = await fetch(path, options);
  } catch (error) {
    throw new ApiError(
      "No pudimos conectar con la aplicación. Comprueba que siga abierta.",
      0,
    );
  }

  const text = await response.text();
  let data = null;
  if (text) {
    try {
      data = JSON.parse(text);
    } catch (error) {
      data = null;
    }
  }

  if (!response.ok) {
    const message =
      data && typeof data.error === "string"
        ? data.error
        : "Algo salió mal. Inténtalo de nuevo.";
    throw new ApiError(message, response.status);
  }

  return data;
}

export const api = {
  bootstrap() {
    return request("/api/bootstrap");
  },
  unlock(passphrase) {
    return request("/api/unlock", { method: "POST", body: { passphrase } });
  },
  workspaces() {
    return request("/api/workspaces");
  },
  createWorkspace(payload) {
    return request("/api/workspaces", { method: "POST", body: payload });
  },
  renameWorkspace(id, title) {
    return request(`/api/workspaces/${encodeURIComponent(id)}`, {
      method: "PATCH",
      body: { title },
    });
  },
  deleteWorkspace(id) {
    return request(`/api/workspaces/${encodeURIComponent(id)}`, {
      method: "DELETE",
    });
  },
  sessions(workspaceId) {
    const query = workspaceId
      ? `?workspaceId=${encodeURIComponent(workspaceId)}`
      : "";
    return request(`/api/sessions${query}`);
  },
  createSession(payload) {
    return request("/api/sessions", { method: "POST", body: payload });
  },
  session(id) {
    return request(`/api/sessions/${encodeURIComponent(id)}`);
  },
  renameSession(id, title) {
    return request(`/api/sessions/${encodeURIComponent(id)}`, {
      method: "PATCH",
      body: { title },
    });
  },
  deleteSession(id) {
    return request(`/api/sessions/${encodeURIComponent(id)}`, {
      method: "DELETE",
    });
  },
  setModality(id, modalityId) {
    return request(`/api/sessions/${encodeURIComponent(id)}/modality`, {
      method: "PATCH",
      body: { modalityId },
    });
  },
  forkSession(id, payload) {
    return request(`/api/sessions/${encodeURIComponent(id)}/fork`, {
      method: "POST",
      body: payload,
    });
  },
  sendMessage(id, content) {
    return request(`/api/sessions/${encodeURIComponent(id)}/messages`, {
      method: "POST",
      body: { content },
    });
  },
  library(workspaceId) {
    return request(
      `/api/workspaces/${encodeURIComponent(workspaceId)}/library`,
    );
  },
  refreshLibrary(workspaceId) {
    return request(
      `/api/workspaces/${encodeURIComponent(workspaceId)}/library/refresh`,
      { method: "POST" },
    );
  },
  addDocument(workspaceId, payload) {
    return request(
      `/api/workspaces/${encodeURIComponent(workspaceId)}/library`,
      { method: "POST", body: payload },
    );
  },
  pickDocuments(workspaceId, payload) {
    return request(
      `/api/workspaces/${encodeURIComponent(workspaceId)}/library/pick`,
      { method: "POST", body: payload || {} },
    );
  },
  deleteDocument(workspaceId, id) {
    return request(
      `/api/workspaces/${encodeURIComponent(workspaceId)}/library/${encodeURIComponent(id)}`,
      { method: "DELETE" },
    );
  },
  memory(sessionId) {
    return request(`/api/sessions/${encodeURIComponent(sessionId)}/memory`);
  },
  clearMemory(sessionId) {
    return request(`/api/sessions/${encodeURIComponent(sessionId)}/memory`, {
      method: "DELETE",
    });
  },
  settings(workspaceId) {
    const query = workspaceId
      ? `?workspaceId=${encodeURIComponent(workspaceId)}`
      : "";
    return request(`/api/settings${query}`);
  },
  saveGlobalSettings(settings) {
    return request("/api/settings/global", {
      method: "PUT",
      body: { settings },
    });
  },
  saveLocalSettings(workspaceId, settings) {
    return request(
      `/api/settings/workspaces/${encodeURIComponent(workspaceId)}`,
      { method: "PUT", body: { settings } },
    );
  },
  createModality(payload) {
    return request("/api/modalities", { method: "POST", body: payload });
  },
  deleteModality(id) {
    return request(`/api/modalities/${encodeURIComponent(id)}`, {
      method: "DELETE",
    });
  },
};
