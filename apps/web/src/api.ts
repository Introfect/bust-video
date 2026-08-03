const API_URL = import.meta.env.VITE_API_URL ?? "http://127.0.0.1:8080";

export class ApiError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

async function parseError(res: Response): Promise<string> {
  try {
    const body = (await res.json()) as { error?: string };
    return body.error ?? res.statusText;
  } catch {
    return res.statusText;
  }
}

function authHeaders(token: string): HeadersInit {
  return {
    Authorization: `Bearer ${token}`,
    "Content-Type": "application/json",
  };
}

export interface AuthResponse {
  token: string;
  userId: string;
  email: string;
}

export interface ProjectListItem {
  id: string;
  title: string;
  updatedAt: string;
}

export interface ProjectResponse {
  id: string;
  title: string;
  createdAt: string;
  updatedAt: string;
}

export interface MediaListItem {
  id: string;
  originalFilename: string;
  contentType: string | null;
  sizeBytes: number | null;
  durationSecs: number | null;
  width: number | null;
  height: number | null;
  thumbnailKey: string | null;
  status: string;
  createdAt: string;
}

export async function register(
  email: string,
  password: string,
): Promise<AuthResponse> {
  const res = await fetch(`${API_URL}/auth/register`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ email, password }),
  });
  if (!res.ok) {
    throw new ApiError(await parseError(res), res.status);
  }
  return res.json() as Promise<AuthResponse>;
}

export async function login(
  email: string,
  password: string,
): Promise<AuthResponse> {
  const res = await fetch(`${API_URL}/auth/login`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ email, password }),
  });
  if (!res.ok) {
    throw new ApiError(await parseError(res), res.status);
  }
  return res.json() as Promise<AuthResponse>;
}

export async function listProjects(token: string): Promise<ProjectListItem[]> {
  const res = await fetch(`${API_URL}/projects`, {
    headers: authHeaders(token),
  });
  if (!res.ok) {
    throw new ApiError(await parseError(res), res.status);
  }
  return res.json() as Promise<ProjectListItem[]>;
}

export async function createProject(
  token: string,
  title: string,
): Promise<ProjectResponse> {
  const res = await fetch(`${API_URL}/projects`, {
    method: "POST",
    headers: authHeaders(token),
    body: JSON.stringify({ title }),
  });
  if (!res.ok) {
    throw new ApiError(await parseError(res), res.status);
  }
  return res.json() as Promise<ProjectResponse>;
}

export async function getProject(
  token: string,
  projectId: string,
): Promise<ProjectResponse> {
  const res = await fetch(`${API_URL}/projects/${projectId}`, {
    headers: authHeaders(token),
  });
  if (!res.ok) {
    throw new ApiError(await parseError(res), res.status);
  }
  return res.json() as Promise<ProjectResponse>;
}

export async function listMedia(
  token: string,
  projectId: string,
): Promise<MediaListItem[]> {
  const res = await fetch(`${API_URL}/projects/${projectId}/media`, {
    headers: authHeaders(token),
  });
  if (!res.ok) {
    throw new ApiError(await parseError(res), res.status);
  }
  return res.json() as Promise<MediaListItem[]>;
}

export function thumbnailUrl(projectId: string, mediaId: string): string {
  return `${API_URL}/projects/${projectId}/media/${mediaId}/thumbnail`;
}

export async function fetchThumbnailBlob(
  token: string,
  projectId: string,
  mediaId: string,
): Promise<Blob> {
  const res = await fetch(thumbnailUrl(projectId, mediaId), {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!res.ok) {
    throw new ApiError(await parseError(res), res.status);
  }
  return res.blob();
}

export async function uploadFile(
  token: string,
  projectId: string,
  file: File,
  chunkSize = 5 * 1024 * 1024,
): Promise<{ mediaId: string }> {
  const createRes = await fetch(`${API_URL}/projects/${projectId}/uploads`, {
    method: "POST",
    headers: authHeaders(token),
    body: JSON.stringify({
      filename: file.name,
      contentType: file.type || "application/octet-stream",
      totalSize: file.size,
      chunkSize,
    }),
  });
  if (!createRes.ok) {
    throw new ApiError(await parseError(createRes), createRes.status);
  }

  const { uploadId, mediaId, chunkSize: serverChunkSize } =
    (await createRes.json()) as {
      uploadId: string;
      mediaId: string;
      chunkSize: number;
    };

  const effectiveChunkSize = serverChunkSize;
  const totalChunks = Math.ceil(file.size / effectiveChunkSize);

  for (let index = 0; index < totalChunks; index++) {
    const start = index * effectiveChunkSize;
    const end = Math.min(start + effectiveChunkSize, file.size);
    const chunk = file.slice(start, end);

    const chunkRes = await fetch(
      `${API_URL}/uploads/${uploadId}/chunks/${index}`,
      {
        method: "PUT",
        headers: {
          Authorization: `Bearer ${token}`,
          "Content-Type": "application/octet-stream",
          "Content-Length": String(chunk.size),
        },
        body: chunk,
      },
    );
    if (!chunkRes.ok) {
      throw new ApiError(await parseError(chunkRes), chunkRes.status);
    }
  }

  const completeRes = await fetch(
    `${API_URL}/uploads/${uploadId}/complete`,
    {
      method: "POST",
      headers: { Authorization: `Bearer ${token}` },
    },
  );
  if (!completeRes.ok) {
    throw new ApiError(await parseError(completeRes), completeRes.status);
  }

  return { mediaId };
}
