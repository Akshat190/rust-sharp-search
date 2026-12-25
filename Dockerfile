# Optional container image. The binary itself needs no Docker.
FROM rust:1.100-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends \
      cmake nasm perl libclang-dev pkg-config clang \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY assets ./assets
RUN cargo build --release --bin sharp-search

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 sharpsearch
COPY --from=build /src/target/release/sharp-search /usr/local/bin/sharp-search
USER sharpsearch
ENTRYPOINT ["/usr/local/bin/sharp-search"]
