import React, { useEffect, useMemo, useState, startTransition } from "react";
import { createRoot } from "react-dom/client";
import { AnimatePresence, motion } from "framer-motion";
import {
  Archive,
  Check,
  Download,
  Moon,
  RefreshCw,
  Search,
  Shield,
  Sun,
  Trash2,
} from "lucide-react";
import "./styles.css";

type Provider = "Claude" | "OpenCode" | "Codex";

type ProviderRootStatus = {
  provider: Provider;
  path?: string;
  exists: boolean;
};

type SessionSummary = {
  provider: Provider;
  id: string;
  title: string;
  projectName?: string;
  projectPath?: string;
  createdAt?: number;
  updatedAt?: number;
  messageCount: number;
  sizeBytes: number;
  summary: string;
  sourcePath: string;
  deletable: boolean;
  stale: boolean;
};

type MessageItem = {
  role: string;
  content: string;
  timestamp?: number;
  model?: string;
  toolName?: string;
};

type SessionDetail = {
  summary: SessionSummary;
  messages: MessageItem[];
  rawPath: string;
};

type ScanResponse = {
  items: SessionSummary[];
  total: number;
  page: number;
  pageSize: number;
  errors: string[];
};

type SortMode = "updatedDesc" | "titleAsc" | "sizeDesc" | "providerAsc";
type ThemeMode = "light" | "dark";

const providerLabels: Record<Provider, string> = {
  Claude: "Claude",
  OpenCode: "OpenCode",
  Codex: "Codex",
};

const isTauri = "__TAURI_INTERNALS__" in window;

function App() {
  const [theme, setTheme] = useState<ThemeMode>(() => (localStorage.getItem("theme") as ThemeMode) || "dark");
  const [token, setToken] = useState(() => localStorage.getItem("token") || "");
  const [password, setPassword] = useState("");
  const [authError, setAuthError] = useState("");
  const [providers, setProviders] = useState<ProviderRootStatus[]>([]);
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [total, setTotal] = useState(0);
  const [errors, setErrors] = useState<string[]>([]);
  const [activeProvider, setActiveProvider] = useState<Provider | "all">("all");
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<SortMode>("updatedDesc");
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(30);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [active, setActive] = useState<SessionSummary | null>(null);
  const [detail, setDetail] = useState<SessionDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [detailLoading, setDetailLoading] = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [countdown, setCountdown] = useState(5);

  const authed = isTauri || Boolean(token);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("theme", theme);
  }, [theme]);

  useEffect(() => {
    if (authed) {
      void loadProviders();
      void loadSessions();
    }
  }, [authed]);

  useEffect(() => {
    if (!authed) return;
    const handle = window.setTimeout(() => {
      startTransition(() => {
        setPage(1);
        void loadSessions(1);
      });
    }, 180);
    return () => window.clearTimeout(handle);
  }, [query, activeProvider, sort, pageSize, token]);

  useEffect(() => {
    if (!active) {
      setDetail(null);
      return;
    }
    void loadDetail(active);
  }, [active?.id, active?.provider]);

  useEffect(() => {
    if (!deleteOpen) return;
    setCountdown(5);
    const interval = window.setInterval(() => {
      setCountdown((value) => {
        if (value <= 1) {
          window.clearInterval(interval);
          return 0;
        }
        return value - 1;
      });
    }, 1000);
    return () => window.clearInterval(interval);
  }, [deleteOpen]);

  const selectedSessions = useMemo(
    () => sessions.filter((session) => selected.has(keyFor(session))),
    [sessions, selected],
  );

  async function callApi<T>(path: string, init?: RequestInit): Promise<T> {
    if (isTauri) {
      const { invoke } = await import("@tauri-apps/api/core");
      if (path.startsWith("/providers")) {
        return { items: await invoke("detect_provider_roots") } as T;
      }
      if (path.startsWith("/sessions/detail/")) {
        const [, , , provider, id] = path.split("/");
        return invoke("get_provider_session_detail", { provider, id }) as Promise<T>;
      }
      if (path.startsWith("/sessions/delete")) {
        const body = JSON.parse(String(init?.body || "{}"));
        return invoke("delete_provider_sessions", { targets: body.targets }) as Promise<T>;
      }
      const url = new URL(`http://local${path}`);
      const provider = url.searchParams.get("provider") || undefined;
      return invoke("scan_provider_sessions", {
        filter: {
          provider,
          query: url.searchParams.get("query") || undefined,
          sort: url.searchParams.get("sort") || undefined,
          page: Number(url.searchParams.get("page") || "1"),
          pageSize: Number(url.searchParams.get("pageSize") || "30"),
        },
      }) as Promise<T>;
    }

    const response = await fetch(`/api${path}`, {
      ...init,
      headers: {
        "Content-Type": "application/json",
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
        ...init?.headers,
      },
    });
    if (!response.ok) {
      throw new Error(await response.text());
    }
    return response.json() as Promise<T>;
  }

  async function login(event: React.FormEvent) {
    event.preventDefault();
    setAuthError("");
    try {
      const response = await fetch("/api/auth/login", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ password }),
      });
      if (!response.ok) throw new Error(await response.text());
      const data = (await response.json()) as { token: string };
      localStorage.setItem("token", data.token);
      setToken(data.token);
    } catch (error) {
      setAuthError(error instanceof Error ? error.message : "登录失败");
    }
  }

  async function loadProviders() {
    const data = await callApi<{ items: ProviderRootStatus[] }>("/providers");
    setProviders(data.items);
  }

  async function loadSessions(nextPage = page) {
    setLoading(true);
    try {
      const params = new URLSearchParams({
        query,
        sort,
        page: String(nextPage),
        pageSize: String(pageSize),
      });
      if (activeProvider !== "all") params.set("provider", activeProvider);
      const data = await callApi<ScanResponse>(`/sessions?${params.toString()}`);
      setSessions(data.items);
      setTotal(data.total);
      setErrors(data.errors);
      setPage(data.page);
      setActive((current) => data.items.find((item) => current && keyFor(item) === keyFor(current)) || data.items[0] || null);
    } finally {
      setLoading(false);
    }
  }

  async function loadDetail(session: SessionSummary) {
    setDetailLoading(true);
    try {
      setDetail(await callApi<SessionDetail>(`/sessions/detail/${session.provider}/${encodeURIComponent(session.id)}`));
    } finally {
      setDetailLoading(false);
    }
  }

  async function confirmDelete() {
    const targets = (selectedSessions.length ? selectedSessions : active ? [active] : []).map((session) => ({
      provider: session.provider,
      id: session.id,
    }));
    await callApi("/sessions/delete", {
      method: "POST",
      body: JSON.stringify({ targets }),
    });
    setDeleteOpen(false);
    setSelected(new Set());
    await loadSessions();
  }

  function toggleSelected(session: SessionSummary) {
    const key = keyFor(session);
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }

  function exportDetail() {
    if (!detail) return;
    const blob = new Blob([JSON.stringify(detail, null, 2)], { type: "application/json" });
    const href = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = href;
    link.download = `${detail.summary.provider}-${detail.summary.id}.json`;
    link.click();
    URL.revokeObjectURL(href);
  }

  if (!authed) {
    return (
      <main className="auth-stage">
        <motion.form className="auth-panel" onSubmit={login} initial={{ opacity: 0, y: 18 }} animate={{ opacity: 1, y: 0 }}>
          <div className="auth-mark"><Shield size={28} /></div>
          <p className="eyebrow">Local archive access</p>
          <h1>AI Conversation Manager</h1>
          <p className="auth-copy">输入本地访问口令后，浏览 Docker 容器挂载的 Claude、OpenCode 与 Codex 会话。</p>
          <input value={password} onChange={(event) => setPassword(event.target.value)} type="password" placeholder="APP_PASSWORD" autoFocus />
          {authError && <p className="error-text">{authError}</p>}
          <button className="primary-action" type="submit">进入工作台</button>
        </motion.form>
      </main>
    );
  }

  return (
    <main className="app-shell">
      <motion.aside className="provider-rail" initial={{ opacity: 0, x: -18 }} animate={{ opacity: 1, x: 0 }}>
        <div>
          <p className="eyebrow">Archive</p>
          <h1>AI Conversation Manager</h1>
        </div>
        <nav className="provider-nav">
          <button className={activeProvider === "all" ? "active" : ""} onClick={() => setActiveProvider("all")}>
            <Archive size={18} /> 全部来源
          </button>
          {(["Claude", "OpenCode", "Codex"] as Provider[]).map((provider) => {
            const status = providers.find((item) => item.provider === provider);
            return (
              <button key={provider} className={activeProvider === provider ? "active" : ""} onClick={() => setActiveProvider(provider)}>
                <span className={status?.exists ? "status-dot ok" : "status-dot"} />
                {providerLabels[provider]}
              </button>
            );
          })}
        </nav>
        <div className="root-list">
          {providers.map((provider) => (
            <div key={provider.provider}>
              <span>{provider.provider}</span>
              <code>{provider.path || "未配置"}</code>
            </div>
          ))}
        </div>
        <button className="ghost-action" onClick={() => setTheme(theme === "dark" ? "light" : "dark")}>
          {theme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
          切换{theme === "dark" ? "明亮" : "黑暗"}
        </button>
      </motion.aside>

      <section className="workspace">
        <motion.header className="command-bar" initial={{ opacity: 0, y: -14 }} animate={{ opacity: 1, y: 0 }}>
          <div className="search-box">
            <Search size={18} />
            <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="搜索标题、项目、路径或摘要" />
          </div>
          <select value={sort} onChange={(event) => setSort(event.target.value as SortMode)}>
            <option value="updatedDesc">最近更新</option>
            <option value="titleAsc">标题 A-Z</option>
            <option value="sizeDesc">体积最大</option>
            <option value="providerAsc">来源分组</option>
          </select>
          <select value={pageSize} onChange={(event) => setPageSize(Number(event.target.value))}>
            <option value={20}>20 / 页</option>
            <option value={30}>30 / 页</option>
            <option value={50}>50 / 页</option>
          </select>
          <button className="secondary-action" onClick={() => loadSessions()} disabled={loading}>
            <RefreshCw size={16} /> 重新扫描
          </button>
          <button className="danger-action" onClick={() => setDeleteOpen(true)} disabled={!selectedSessions.length && !active}>
            <Trash2 size={16} /> 删除
          </button>
        </motion.header>

        <div className="status-line">
          <span>{loading ? "正在扫描..." : `共 ${total} 个会话`}</span>
          <span>{selectedSessions.length ? `已选择 ${selectedSessions.length}` : "未选择批量项"}</span>
          {errors.map((error) => <span className="error-chip" key={error}>{error}</span>)}
        </div>

        <section className="content-grid">
          <motion.div className="session-ledger" initial="hidden" animate="show" variants={{ hidden: {}, show: { transition: { staggerChildren: 0.035 } } }}>
            <AnimatePresence mode="popLayout">
              {sessions.map((session) => (
                <motion.article
                  layout
                  key={keyFor(session)}
                  className={`session-row ${active && keyFor(active) === keyFor(session) ? "active" : ""}`}
                  variants={{ hidden: { opacity: 0, y: 10 }, show: { opacity: 1, y: 0 } }}
                  exit={{ opacity: 0, scale: 0.98 }}
                  onClick={() => setActive(session)}
                >
                  <button
                    className={`check ${selected.has(keyFor(session)) ? "checked" : ""}`}
                    onClick={(event) => {
                      event.stopPropagation();
                      toggleSelected(session);
                    }}
                    aria-label="选择会话"
                  >
                    {selected.has(keyFor(session)) && <Check size={13} />}
                  </button>
                  <div>
                    <div className="session-meta">
                      <span>{session.provider}</span>
                      <span>{formatDate(session.updatedAt)}</span>
                      <span>{formatBytes(session.sizeBytes)}</span>
                    </div>
                    <h2>{session.title}</h2>
                    <p>{session.summary}</p>
                    <code>{session.projectPath || session.sourcePath}</code>
                  </div>
                </motion.article>
              ))}
            </AnimatePresence>
            {!sessions.length && <div className="empty-state">没有找到会话。请确认目录挂载或本机默认路径。</div>}
            <div className="pager">
              <button onClick={() => loadSessions(Math.max(1, page - 1))} disabled={page <= 1}>上一页</button>
              <span>{page} / {Math.max(1, Math.ceil(total / pageSize))}</span>
              <button onClick={() => loadSessions(page + 1)} disabled={page >= Math.ceil(total / pageSize)}>下一页</button>
            </div>
          </motion.div>

          <motion.aside className="inspector" layout>
            {!active && <div className="empty-state">选择一个会话查看完整对话。</div>}
            {active && (
              <>
                <div className="inspector-head">
                  <p className="eyebrow">{active.provider}</p>
                  <h2>{active.title}</h2>
                  <p>{active.sourcePath}</p>
                  <div className="inspector-actions">
                    <button className="secondary-action" onClick={exportDetail} disabled={!detail}>
                      <Download size={16} /> 导出
                    </button>
                    <button className="danger-action" onClick={() => setDeleteOpen(true)}>
                      <Trash2 size={16} /> 删除当前
                    </button>
                  </div>
                </div>
                <div className="message-stream">
                  {detailLoading && <div className="empty-state">正在加载对话...</div>}
                  {detail?.messages.map((message, index) => (
                    <motion.section
                      className="message-block"
                      key={`${message.timestamp}-${index}`}
                      initial={{ opacity: 0, y: 8 }}
                      animate={{ opacity: 1, y: 0 }}
                      transition={{ delay: Math.min(index * 0.015, 0.25) }}
                    >
                      <div>
                        <span>{message.role}</span>
                        <time>{formatDate(message.timestamp)}</time>
                      </div>
                      <p>{message.content || "无文本内容"}</p>
                    </motion.section>
                  ))}
                </div>
              </>
            )}
          </motion.aside>
        </section>
      </section>

      <AnimatePresence>
        {deleteOpen && (
          <motion.div className="modal-backdrop" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
            <motion.div className="delete-modal" initial={{ opacity: 0, y: 24, scale: 0.98 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: 18 }}>
              <p className="eyebrow">Danger zone</p>
              <h2>确认删除本地会话</h2>
              <p>将删除 {selectedSessions.length || (active ? 1 : 0)} 个会话。OpenCode SQLite 会先创建备份，其他 Provider 删除源文件。</p>
              <div className="modal-actions">
                <button className="secondary-action" onClick={() => setDeleteOpen(false)}>取消</button>
                <button className="danger-action" onClick={confirmDelete} disabled={countdown > 0}>
                  {countdown > 0 ? `${countdown}s 后可删除` : "确认删除"}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </main>
  );
}

function keyFor(session: SessionSummary) {
  return `${session.provider}:${session.id}`;
}

function formatDate(value?: number) {
  if (!value) return "-";
  return new Intl.DateTimeFormat("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(value));
}

function formatBytes(bytes: number) {
  if (!bytes) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value.toFixed(value >= 10 || index === 0 ? 0 : 1)} ${units[index]}`;
}

createRoot(document.getElementById("root")!).render(<App />);

