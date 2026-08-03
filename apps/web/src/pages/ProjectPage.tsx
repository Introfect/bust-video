import { useCallback, useEffect, useState } from "react";
import { Link, Navigate, useParams } from "react-router-dom";
import * as api from "../api";
import { useAuth } from "../auth";

function Thumbnail({
  token,
  projectId,
  mediaId,
}: {
  token: string;
  projectId: string;
  mediaId: string;
}) {
  const [src, setSrc] = useState<string | null>(null);

  useEffect(() => {
    let objectUrl: string | null = null;
    let cancelled = false;

    void (async () => {
      try {
        const blob = await api.fetchThumbnailBlob(token, projectId, mediaId);
        if (cancelled) return;
        objectUrl = URL.createObjectURL(blob);
        setSrc(objectUrl);
      } catch {
        if (!cancelled) setSrc(null);
      }
    })();

    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [token, projectId, mediaId]);

  if (!src) {
    return <div className="media-thumb" />;
  }

  return <img className="media-thumb" src={src} alt="" />;
}

function formatDuration(secs: number | null): string {
  if (secs === null) return "—";
  const s = Math.round(secs);
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return m > 0 ? `${m}:${String(rem).padStart(2, "0")}` : `${s}s`;
}

export function ProjectPage() {
  const { id } = useParams<{ id: string }>();
  const { token, isAuthenticated } = useAuth();
  const [project, setProject] = useState<api.ProjectResponse | null>(null);
  const [media, setMedia] = useState<api.MediaListItem[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [uploading, setUploading] = useState(false);

  const loadMedia = useCallback(async () => {
    if (!token || !id) return;
    try {
      const list = await api.listMedia(token, id);
      setMedia(list);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load media");
    }
  }, [token, id]);

  useEffect(() => {
    if (!token || !id) return;
    void (async () => {
      try {
        const p = await api.getProject(token, id);
        setProject(p);
      } catch (err) {
        setError(err instanceof Error ? err.message : "Project not found");
      }
    })();
  }, [token, id]);

  useEffect(() => {
    void loadMedia();
  }, [loadMedia]);

  const hasPending = media.some(
    (m) => m.status === "uploading" || m.status === "processing",
  );

  useEffect(() => {
    if (!hasPending) return;
    const timer = setInterval(() => {
      void loadMedia();
    }, 2000);
    return () => clearInterval(timer);
  }, [hasPending, loadMedia]);

  if (!isAuthenticated) {
    return <Navigate to="/login" replace />;
  }

  async function handleUpload(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    if (!file || !token || !id) return;
    setUploading(true);
    setError(null);
    try {
      await api.uploadFile(token, id, file);
      await loadMedia();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Upload failed");
    } finally {
      setUploading(false);
      e.target.value = "";
    }
  }

  return (
    <div className="container">
      <header className="app-header">
        <div>
          <Link to="/projects" className="muted">
            ← Projects
          </Link>
          <h1>{project?.title ?? "Project"}</h1>
        </div>
      </header>

      <div className="card stack">
        <div>
          <label>
            Upload video
            <input
              type="file"
              accept="video/*"
              onChange={handleUpload}
              disabled={uploading}
            />
          </label>
          {uploading && <p className="muted">Uploading…</p>}
        </div>

        {error && <p className="error">{error}</p>}

        {media.length === 0 ? (
          <p className="muted">No media yet. Upload a video to get started.</p>
        ) : (
          <ul className="media-list">
            {media.map((item) => (
              <li key={item.id} className="media-item">
                {item.status === "ready" && token && id ? (
                  <Thumbnail token={token} projectId={id} mediaId={item.id} />
                ) : (
                  <div className="media-thumb" />
                )}
                <div className="media-meta">
                  <div className="row" style={{ justifyContent: "space-between" }}>
                    <strong>{item.originalFilename}</strong>
                    <span className={`status status-${item.status}`}>
                      {item.status}
                    </span>
                  </div>
                  <p className="muted" style={{ margin: "0.25rem 0 0" }}>
                    Duration: {formatDuration(item.durationSecs)}
                    {item.width && item.height
                      ? ` · ${item.width}×${item.height}`
                      : ""}
                  </p>
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
