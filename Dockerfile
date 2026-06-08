FROM node:22-bookworm AS frontend
WORKDIR /app
COPY package.json pnpm-workspace.yaml ./
COPY apps/frontend/package.json apps/frontend/package.json
RUN corepack enable && pnpm install --filter @ai-conversation-manager/frontend --frozen-lockfile=false
COPY apps/frontend apps/frontend
RUN pnpm --filter @ai-conversation-manager/frontend build

FROM rust:1-bookworm AS server
WORKDIR /app
COPY Cargo.toml ./
COPY crates crates
COPY --from=frontend /app/apps/frontend/dist apps/frontend/dist
RUN cargo build --release -p ai-conversation-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=server /app/target/release/ai-conversation-server /usr/local/bin/ai-conversation-server
COPY --from=frontend /app/apps/frontend/dist /app/public
ENV APP_STATIC_DIR=/app/public
ENV APP_BIND=0.0.0.0:8787
EXPOSE 8787
CMD ["ai-conversation-server"]

