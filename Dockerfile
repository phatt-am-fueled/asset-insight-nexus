# ---- build stage ----
FROM rust:1.88-slim AS build
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && printf 'fn main() {}\n' > src/main.rs && cargo build --release
COPY src ./src
RUN touch src/main.rs && cargo build --release

# ---- runtime stage ----
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /app/target/release/asset-insight-rs /app/asset-insight-rs
COPY web ./web
# data/ is never baked into the image — mount a volume (see docker-compose.yml)
RUN mkdir -p /app/data
ENV AINS_BIND=0.0.0.0:6767 \
    AINS_PORT=6767 \
    AINS_WEB=/app/web \
    AINS_DATA=/app/data/ain.db
EXPOSE 6767
CMD ["/app/asset-insight-rs"]
