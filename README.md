# AI Conversation Manager

一个本地 AI 会话管理器，支持 Claude Code、OpenCode 和 Codex 的会话浏览、搜索、预览、导出与安全删除。

## 功能

- Windows 11 桌面端：Tauri NSIS 安装器 EXE。
- Web 容器端：Docker Compose 运行，通过浏览器访问。
- Provider：Claude Code、OpenCode、Codex。
- 统一会话列表：搜索、Provider 筛选、分页、排序、详情预览。
- 安全删除：危险操作倒计时确认，OpenCode SQLite 删除前自动备份。
- 明亮/黑暗主题：本地持久化。

## 开发

```powershell
pnpm install
pnpm dev:web
```

桌面端：

```powershell
pnpm dev:desktop
pnpm build:desktop
```

Web 容器：

```powershell
Copy-Item .env.example .env
docker compose up --build
```

默认访问 `http://127.0.0.1:8787`。

## 数据目录

- Claude Code：`%USERPROFILE%\.claude\projects\**\*.jsonl`
- OpenCode：`%USERPROFILE%\.local\share\opencode`
- Codex：`%USERPROFILE%\.codex\sessions\**\*.jsonl`

Docker 模式需要把这些宿主机目录挂载到容器内 `/data/claude`、`/data/opencode`、`/data/codex`。

