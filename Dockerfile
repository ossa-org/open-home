# syntax=docker/dockerfile:1
FROM node:26-trixie-slim AS web
WORKDIR /web
COPY web/package.json web/pnpm-lock.yaml ./
RUN npm install --global --allow-scripts=pnpm "$(node -p 'require("./package.json").packageManager')" \
    && pnpm install --frozen-lockfile
COPY web ./
RUN pnpm build

FROM rust:1.100-slim-trixie AS server
WORKDIR /src/open-home
COPY Cargo.toml Cargo.lock catalog.json ./
COPY crates ./crates
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/open-home/target \
    cargo build --release --locked -p open-home-server \
    && cp target/release/open-home-server /open-home

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tini \
    && rm -rf /var/lib/apt/lists/*
COPY --from=server /open-home /usr/local/bin/open-home
COPY --from=web /web/dist /usr/share/open-home
ENV OPEN_HOME_ADDRESS=0.0.0.0:8080 \
    OPEN_HOME_DATA=/data \
    OPEN_HOME_BACKUPS=/backups \
    OPEN_HOME_SOCKETS=/run/open-home \
    OPEN_HOME_WEB=/usr/share/open-home
VOLUME ["/data", "/backups"]
EXPOSE 8080
ENTRYPOINT ["tini", "--", "open-home"]
