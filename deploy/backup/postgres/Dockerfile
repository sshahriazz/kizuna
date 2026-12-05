# kizuna-postgres: the official PostgreSQL 18 Alpine image, unchanged, plus
# pgBackRest (built here from its pinned release tarball) and the backup
# scripts in deploy/backup/bin (slice 2.11, docs/03-DATABASE-DESIGN.md §11.1).
#
# Why an image of our own: Postgres runs `archive_command` itself, so the
# pgBackRest binary must be inside the Postgres container; the official image
# has none, and Alpine's package lags PostgreSQL releases. The backup side
# (service `pgbackrest` in kizuna-db.compose.yml) runs the same image, so both
# always have the same pgBackRest version, the same uid (postgres = 70) and
# the same paths.
#
# Built by .github/workflows/backup-images.yml on a native arm64 runner (the
# Dokploy server is aarch64), context deploy/backup, and pushed as
# ghcr.io/<owner>/kizuna-postgres:18.7-r<VERSION>. Bump deploy/backup/VERSION
# (and the tag in the compose files) whenever this file or bin/ changes.

# ── build pgBackRest against the image's own libpq, OpenSSL and libxml2 ──
FROM postgres:18.7-alpine3.24@sha256:0115267ab5a509022df9319c77be365cef335adb71556c75f60f5360ee247e71 AS build
ARG PGBACKREST_VERSION=2.60.1
ARG PGBACKREST_SHA256=9a8aaf770e5e57c18426d5c2fa34e749db1ecb2d56979bf064550d5493a2df55
# curl-dev only so pkg-config resolves libpq: PostgreSQL 18's libpq.pc lists
# libcurl in Requires.private (for libpq-oauth; libpq.so itself doesn't link
# it, src/interfaces/libpq/Makefile), and pkgconf checks those too.
# py3-yaml: the release archive (unlike a `meson dist` tarball) doesn't carry
# the generated sources, so build/build.py generates them, and it needs PyYAML
# (its only import outside the standard library in 2.60.1).
RUN apk add --no-cache build-base meson pkgconf openssl-dev libxml2-dev lz4-dev zstd-dev bzip2-dev zlib-dev curl-dev py3-yaml \
 && wget -q -O /tmp/pgbackrest.tar.gz \
      "https://github.com/pgbackrest/pgbackrest/archive/release/${PGBACKREST_VERSION}.tar.gz" \
 && echo "${PGBACKREST_SHA256}  /tmp/pgbackrest.tar.gz" | sha256sum -c - \
 && tar -xzf /tmp/pgbackrest.tar.gz -C /tmp \
 && cd "/tmp/pgbackrest-release-${PGBACKREST_VERSION}" \
 && PKG_CONFIG_PATH=/usr/local/lib/pkgconfig meson setup build --buildtype=release \
      -Dlibssh2=disabled -Dlibsystemd=disabled -Dlibzstd=enabled \
 && meson compile -C build \
 && strip build/src/pgbackrest \
 && install -m 0755 build/src/pgbackrest /usr/local/bin/pgbackrest \
 && /usr/local/bin/pgbackrest version

# ── the runtime image ──
FROM postgres:18.7-alpine3.24@sha256:0115267ab5a509022df9319c77be365cef335adb71556c75f60f5360ee247e71
# Runtime libraries pgBackRest links (most are already in the image) and jq
# for the scripts. Nothing else: no compiler, no curl. /etc/pgbackrest/conf.d
# (pgBackRest's default include path) is where the off-site repo2's options go
# when its credentials are set (bin/lib.sh repo2_setup); empty otherwise.
RUN apk add --no-cache libxml2 lz4-libs zstd-libs libbz2 zlib jq \
 && install -d -o postgres -g postgres -m 0700 /var/lib/pgbackrest-state /var/log/pgbackrest \
 && install -d -m 0755 /etc/pgbackrest /usr/local/lib/kizuna-backup \
 && install -d -o postgres -g postgres -m 0755 /etc/pgbackrest/conf.d
COPY --from=build /usr/local/bin/pgbackrest /usr/local/bin/pgbackrest
COPY bin/lib.sh bin/postgres-entrypoint.sh bin/pgbackrest-sidecar.sh bin/drill-postgres.sh bin/drill-check.sh bin/drill-decrypt.py /usr/local/lib/kizuna-backup/
RUN chmod 0755 /usr/local/lib/kizuna-backup/*.sh && pgbackrest version
LABEL org.opencontainers.image.description="PostgreSQL 18 (official Alpine image) with pgBackRest for Kizuna backups"
