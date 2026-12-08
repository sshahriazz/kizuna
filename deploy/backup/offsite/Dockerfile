# kizuna-offsite: the official rclone image, unchanged, plus the backup job
# in deploy/backup/bin (slice 2.11, docs/03-DATABASE-DESIGN.md §11.1).
#
# Runs as the compose kizuna-backup on the Dokploy server: once a day an
# OpenBao snapshot to SeaweedFS; and, once off-site is switched on (R2
# credentials only, no rebuild), rclone copies of the OpenBao snapshots, the
# erasure ledger and the attachments to the off-site bucket (Cloudflare R2),
# and a measurement of the off-site footprint against R2's free tier. The
# restore drill (kizuna-drill.compose.yml) uses it to fetch the OpenBao
# snapshot and the erasure ledger's copies (from SeaweedFS, or from R2);
# /ledger is where the drill-ledger volume mounts (owned by nobody, so a
# fresh volume is too).
#
# Built by .github/workflows/backup-images.yml (native arm64), context
# deploy/backup, pushed as ghcr.io/<owner>/kizuna-offsite:1.76.0-r<VERSION>.
FROM rclone/rclone:1.76.0@sha256:7cbeec24a44f206067597c0368be4de90ae19a64d5113c7d1938bd737a81e466
# jq for the scripts, curl for OpenBao (binary snapshot bodies, PUT, status codes).
RUN apk add --no-cache jq curl \
 && install -d -o 65534 -g 65534 -m 0700 /var/lib/kizuna-offsite \
 && install -d -o 65534 -g 65534 -m 0755 /ledger \
 && install -d -m 0755 /usr/local/lib/kizuna-backup
COPY bin/lib.sh bin/offsite.sh bin/drill-openbao.sh /usr/local/lib/kizuna-backup/
RUN chmod 0755 /usr/local/lib/kizuna-backup/*.sh && rclone version
USER 65534:65534
ENTRYPOINT ["/usr/local/lib/kizuna-backup/offsite.sh"]
LABEL org.opencontainers.image.description="rclone with Kizuna's backup job (OpenBao snapshots, off-site copies)"
