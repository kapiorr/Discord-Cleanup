# ---- build stage (Alpine, musl) ----------------------------------------------------------
FROM rust:1-alpine AS build
WORKDIR /app

# musl C library headers + a static OpenSSL, so the binary has no runtime dependencies.
RUN apk add --no-cache musl-dev openssl-dev openssl-libs-static pkgconf
ENV OPENSSL_STATIC=1 \
    OPENSSL_LIB_DIR=/usr/lib \
    OPENSSL_INCLUDE_DIR=/usr/include

COPY Cargo.toml Cargo.lock ./
COPY src ./src

# One plain build (no dependency pre-caching tricks, which can leave a stale placeholder
# binary behind). The size check fails the build if something went wrong.
RUN touch src/main.rs src/lib.rs \
    && cargo build --release --locked \
    && test "$(stat -c %s target/release/discord-cleaner-bot)" -gt 2000000

# ---- runtime stage -----------------------------------------------------------------------
FROM alpine:3
RUN apk add --no-cache ca-certificates tzdata

COPY --from=build /app/target/release/discord-cleaner-bot /usr/local/bin/discord-cleaner-bot

HEALTHCHECK --interval=60s --timeout=10s --start-period=90s --retries=3 \
    CMD ["discord-cleaner-bot", "--healthcheck"]
CMD ["discord-cleaner-bot"]
