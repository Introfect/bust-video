import { useCallback, useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import * as api from "../api";
import { useAuth } from "../auth";

export function ProjectsPage() {
  const { token, email, logout, isAuthenticated } = useAuth();
  const [projects, setProjects] = useState<api.ProjectListItem[]>([]);
  const [title, setTitle] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [creating, setCreating] = useState(false);

  const loadProjects = useCallback(async () => {
    if (!token) return;
    setError(null);
    try {
      const list = await api.listProjects(token);
      setProjects(list);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load projects");
    } finally {
      setLoading(false);
    }
  }, [token]);

  useEffect(() => {
    void loadProjects();
  }, [loadProjects]);

  if (!isAuthenticated) {
    return <Navigate to="/login" replace />;
  }

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    if (!token || !title.trim()) return;
    setCreating(true);
    setError(null);
    try {
      await api.createProject(token, title.trim());
      setTitle("");
      await loadProjects();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create project");
    } finally {
      setCreating(false);
    }
  }

  return (
    <div className="container">
      <header className="app-header">
        <h1>Projects</h1>
        <div className="row">
          <span className="muted">{email}</span>
          <button type="button" className="secondary" onClick={logout}>
            Log out
          </button>
        </div>
      </header>

      <div className="card stack">
        <form className="row" onSubmit={handleCreate}>
          <label style={{ flex: 1 }}>
            New project
            <input
              type="text"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="Project title"
              required
            />
          </label>
          <button type="submit" disabled={creating} style={{ alignSelf: "flex-end" }}>
            {creating ? "Creating…" : "Create"}
          </button>
        </form>

        {error && <p className="error">{error}</p>}

        {loading ? (
          <p className="muted">Loading projects…</p>
        ) : projects.length === 0 ? (
          <p className="muted">No projects yet. Create one above.</p>
        ) : (
          <ul className="project-list">
            {projects.map((project) => (
              <li key={project.id}>
                <Link to={`/projects/${project.id}`}>{project.title}</Link>
                <div className="muted">
                  Updated {new Date(project.updatedAt).toLocaleString()}
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
