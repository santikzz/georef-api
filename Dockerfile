# the rust version matches rust-version in Cargo.toml
FROM rust:1.99-slim-trixie AS builder
WORKDIR /app
COPY . .
# the compilers use about 4.2 GB of memory with 20 parallel jobs and 1.8 GB with 3.
# on a host with less memory: --build-arg CARGO_BUILD_JOBS=1
ARG CARGO_BUILD_JOBS=default
# the cache mounts keep the downloaded and the compiled dependencies between builds.
# cargo compares file times, not file content: a changed file with an old time gives a stale binary
# from the cached target/. the clean makes each build compile the app itself again.
# target/ is a cache mount, so the binary must leave it in the same step.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=georef-api-target,target=/app/target \
    cargo clean --release --package georef-api \
    && cargo build --release --locked \
    && cp target/release/georef-api /usr/local/bin/georef-api

FROM debian:trixie-slim
# ca-certificates: the import downloads over https. curl: the health check.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10001 --no-create-home georef
# the framework reads public/ and storage/ next to the binary
WORKDIR /app
COPY --from=builder /usr/local/bin/georef-api ./
COPY public ./public
# a new named volume on /app/storage gets this owner
RUN install -d -o georef -g georef storage storage/app storage/logs
USER georef
ENV SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000
EXPOSE 8000
HEALTHCHECK --interval=30s --timeout=3s --start-period=30s \
    CMD curl -fsS -o /dev/null http://127.0.0.1:8000/up || exit 1
CMD ["./georef-api"]
