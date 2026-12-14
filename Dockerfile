# syntax=docker/dockerfile:1
FROM node:26-trixie-slim@sha256:d1bc497dd8ceb2b022365a924f667bca16d1cfe64079911ede70f426a8346818 AS web
WORKDIR /web
COPY web/package.json web/pnpm-lock.yaml ./
RUN npm install --global --allow-scripts=pnpm "$(node -p 'require("./package.json").packageManager')" \
    && pnpm install --frozen-lockfile
COPY web ./
RUN pnpm build

FROM rust:1.100-slim-trixie@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578 AS server
WORKDIR /src/open-home
COPY Cargo.toml Cargo.lock catalog.json ./
COPY crates ./crates
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/open-home/target \
    cargo build --release --locked -p open-home-server \
    && cp target/release/open-home-server /open-home

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
LABEL org.opencontainers.image.source="https://github.com/ossa-org/open-home" \
    org.opencontainers.image.description="A local portal for the things in a home" \
    org.opencontainers.image.licenses="MIT OR Apache-2.0"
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
