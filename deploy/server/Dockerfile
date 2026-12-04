# The kizuna server image (dev server on Dokploy; prod later).
#
# The binary is built by .github/workflows/server-image.yml on a native
# arm64 runner (glibc 2.39) and copied in with the configs, so the image
# holds no compiler, shell or package manager: distroless cc (glibc 2.41,
# CA certificates), user nonroot. ~40 MB.
#
# Context (staged by the workflow): kizuna, config/*.toml.
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:29ee70762214fe8190cea04ef1c0a84a8365879e047ce8f911ae5a5ab2355fa2

COPY kizuna /usr/local/bin/kizuna
COPY config/ /etc/kizuna/

ENV KIZUNA_CONFIG=/etc/kizuna/kizuna.dev-server.toml
USER nonroot
EXPOSE 7400
ENTRYPOINT ["/usr/local/bin/kizuna"]
CMD ["serve"]
