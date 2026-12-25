# QuitLock Circle, for Docker and Podman alike. Build the server first:
#
#   ./gradlew :server:container
#   podman build -t quitlock-circle .
#
# There is no RUN here, so an image for another architecture builds anywhere.
# The Java version must match gradle/libs.versions.toml.
FROM docker.io/library/eclipse-temurin:27-jre

# Set by the builder: amd64 or arm64.
ARG TARGETARCH

COPY server/build/install/circle/bin/circle /app/bin/circle
COPY server/build/install/circle/lib/ /app/lib/
COPY server/build/native/${TARGETARCH}/ /app/native/
COPY --chmod=755 containers/health /app/bin/health
# A folder this user owns. A new volume starts as a copy of it, owner included.
COPY --chown=10001:10001 containers/empty/ /data/

# The licences ask for their text to come along.
COPY LICENSE /app/LICENSE
COPY server/build/licenses/LICENSE-quitlock /app/LICENSE-quitlock
LABEL org.opencontainers.image.title="QuitLock Circle" \
    org.opencontainers.image.licenses="AGPL-3.0-or-later AND GPL-3.0-or-later"

ENV PATH="/app/bin:/opt/java/openjdk/bin:/usr/bin:/bin" \
    JAVA_OPTS="-Dorg.sqlite.lib.path=/app/native -XX:-UsePerfData" \
    CIRCLE_BIND=0.0.0.0 \
    CIRCLE_PORT=8080 \
    CIRCLE_DATA=/data

USER 10001:10001
WORKDIR /data
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["/app/bin/circle"]
