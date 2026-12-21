# ragc emulator — one static binary, no runtime files (web DSKY panel is
# embedded via include_str!).
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release -p ragc && strip target/release/ragc

FROM scratch
COPY --from=build /src/target/release/ragc /ragc
ENTRYPOINT ["/ragc"]
CMD ["validation"]

# Browser panel usage:
#   docker run --rm -p 8080:8080 ghcr.io/quartztester/ragc \
#     validation --dsky-web --dsky-web-host 0.0.0.0
