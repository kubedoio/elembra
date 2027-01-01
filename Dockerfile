FROM node:24-bookworm-slim AS web
WORKDIR /web
COPY apps/web/package*.json ./
RUN npm ci --ignore-scripts --no-audit --no-fund
COPY apps/web/ ./
RUN npm run build

FROM rust:1.97.1-bookworm AS server
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates/ crates/
COPY apps/server/ apps/server/
RUN cargo build --release --locked -p elembra-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* && mkdir /objects && chown 10001:10001 /objects
COPY --from=web /web/build/ /web/
COPY --from=server /src/target/release/elembra-server /usr/local/bin/elembra
ENV WEB_ROOT=/web
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/elembra"]
