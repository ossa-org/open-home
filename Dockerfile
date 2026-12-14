# syntax=docker/dockerfile:1
FROM --platform=$BUILDPLATFORM node:26-trixie-slim@sha256:d1bc497dd8ceb2b022365a924f667bca16d1cfe64079911ede70f426a8346818 AS web
WORKDIR /web
COPY web/package.json web/pnpm-lock.yaml ./
RUN npm install --global --allow-scripts=pnpm "$(node -p 'require("./package.json").packageManager')" \
    && pnpm install --frozen-lockfile
COPY web ./
RUN pnpm build

FROM --platform=$BUILDPLATFORM rust:1.100-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc AS server
ARG BUILDARCH TARGETARCH
ENV CARGO_TARGET_DIR=/bookworm
WORKDIR /src/open-home
RUN case "$TARGETARCH" in \
        amd64) debian=amd64 gcc=x86_64-linux-gnu rust=x86_64-unknown-linux-gnu ;; \
        arm64) debian=arm64 gcc=aarch64-linux-gnu rust=aarch64-unknown-linux-gnu ;; \
        arm) debian=armhf gcc=arm-linux-gnueabihf rust=armv7-unknown-linux-gnueabihf ;; \
        riscv64) debian=riscv64 gcc=riscv64-linux-gnu rust=riscv64gc-unknown-linux-gnu ;; \
        *) echo "there is no build for $TARGETARCH" >&2 && exit 1 ;; \
    esac \
    && echo "$rust" > /triple \
    && mkdir -p .cargo \
    && printf '[build]\ntarget = "%s"\n' "$rust" > .cargo/config.toml \
    && rustup target add "$rust" \
    && if [ "$BUILDARCH" != "$TARGETARCH" ]; then \
        apt-get update \
        && apt-get install -y --no-install-recommends "gcc-$(echo "$gcc" | tr _ -)" "libc6-dev-$debian-cross" \
        && printf '[target.%s]\nlinker = "%s-gcc"\n' "$rust" "$gcc" >> .cargo/config.toml; \
    fi
COPY Cargo.toml Cargo.lock catalog.json ./
COPY crates ./crates
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/bookworm \
    cargo build --release --locked -p open-home-server \
    && cp "/bookworm/$(cat /triple)/release/open-home-server" /open-home

FROM server AS packed
COPY --from=web /web/dist /package/web
COPY LICENSE-MIT LICENSE-APACHE scripts/install.sh /package/
RUN install -D /open-home /package/bin/open-home \
    && sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml > /package/VERSION \
    && case "$TARGETARCH" in amd64) arch=x86_64 ;; arm64) arch=aarch64 ;; *) arch="$TARGETARCH" ;; esac \
    && mkdir /out \
    && tar --owner=0 --group=0 -czf "/out/open-home-linux-$arch.tar.gz" -C /package .

FROM scratch AS package
COPY --from=packed /out /

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
LABEL org.opencontainers.image.source="https://github.com/ossa-org/open-home" \
    org.opencontainers.image.description="A local portal for the things in a home" \
    org.opencontainers.image.licenses="MIT OR Apache-2.0"
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tini \
    && rm -rf /var/lib/apt/lists/*
COPY --from=server /open-home /usr/local/bin/open-home
COPY --from=web /web/dist /usr/share/open-home
ENV OPEN_HOME_ADDRESS=0.0.0.0:8443 \
    OPEN_HOME_DATA=/data \
    OPEN_HOME_BACKUPS=/backups \
    OPEN_HOME_SOCKETS=/run/open-home \
    OPEN_HOME_WEB=/usr/share/open-home \
    MALLOC_ARENA_MAX=2 \
    MALLOC_TRIM_THRESHOLD_=131072
VOLUME ["/data", "/backups"]
EXPOSE 8443
ENTRYPOINT ["tini", "--", "open-home"]
