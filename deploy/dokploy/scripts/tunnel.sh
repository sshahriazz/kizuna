#!/usr/bin/env bash
# Forward the internal Kizuna services of one environment to this machine.
# Nothing internal is on the internet (ADR 032): each service listens on the
# server's loopback only, and this SSH tunnel maps the same port here.
#
#   dev:  OpenBao :18200  S3 :18333  OpenSearch :19200  OpenObserve :15080
#         NATS :14222  Valkey :16379  SpiceDB :15051
#
# Usage: just tunnel            (KIZUNA_ENV=dev, SSH alias "bitbound")
#        KIZUNA_ENV=prod KIZUNA_SSH_HOST=<alias> deploy/dokploy/scripts/tunnel.sh
# Leave it running in its own terminal; Ctrl-C closes it.
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need ssh
args=()
for p in $TUNNEL_PORTS; do args+=(-L "127.0.0.1:$p:127.0.0.1:$p"); done
echo "tunnel to $SSH_HOST ($KIZUNA_ENV): ports $TUNNEL_PORTS on 127.0.0.1 (Ctrl-C to close)"
exec ssh -N -o ExitOnForwardFailure=yes -o ServerAliveInterval=30 -o ServerAliveCountMax=3 "${args[@]}" "$SSH_HOST"
