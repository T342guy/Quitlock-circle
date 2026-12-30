# QuitLock Circle, for Docker and Podman alike:
#
#   podman build -t quitlock-circle .
#
# The image is one program that needs nothing else, on an empty base: no shell,
# no package manager and no libraries, so there is nothing else to update.
FROM docker.io/library/rust:1.101.0-alpine AS build

WORKDIR /src/circle
COPY Cargo.toml Cargo.lock ./
COPY assets/ assets/
COPY src/ src/
RUN cargo build --release --locked --bin quitlock-circle

# The licences of what is compiled in ask for their text to come along.
RUN set -eu; \
    mkdir -p /image/bin /image/data /image/licenses; \
    cp target/release/quitlock-circle /image/bin/; \
    cp assets/fonts/OFL-*.txt /image/licenses/; \
    for crate in "$CARGO_HOME"/registry/src/*/*/; do \
        name=$(basename "$crate"); \
        for text in "$crate"LICEN[CS]E* "$crate"COPYING* "$crate"NOTICE*; do \
            if [ -f "$text" ]; then cp "$text" "/image/licenses/$name-$(basename "$text")"; fi; \
        done; \
    done

FROM scratch

COPY --from=build /image/bin/ /bin/
COPY --from=build /image/licenses/ /licenses/
COPY LICENSE /licenses/quitlock-circle-LICENSE
# A folder this user owns. A new volume starts as a copy of it, owner included.
COPY --from=build --chown=10001:10001 /image/data/ /data/

LABEL org.opencontainers.image.title="QuitLock Circle" \
    org.opencontainers.image.description="A self-hosted server for a group that uses QuitLock" \
    org.opencontainers.image.source="https://github.com/T342guy/Quitlock-circle" \
    org.opencontainers.image.licenses="AGPL-3.0-or-later AND GPL-3.0-or-later"

ENV PATH=/bin \
    CIRCLE_BIND=0.0.0.0 \
    CIRCLE_PORT=8080 \
    CIRCLE_DATA=/data

USER 10001:10001
WORKDIR /data
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["/bin/quitlock-circle"]
