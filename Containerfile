# `reef serve`, from the static binaries in dist/<arch>/. The project is mounted
# at /project, which the server writes translations into, and the store is in
# /data.
FROM gcr.io/distroless/static-debian12@sha256:d75cdd72874d4790092fcb1b058493ecf6bb5bf2b2b897045b00ff01d91843f2
ARG TARGETARCH
LABEL org.opencontainers.image.title="reef" \
      org.opencontainers.image.description="Translate an app: the editor, its checks and its engines." \
      org.opencontainers.image.source="https://github.com/nightworksio/reef"
COPY --chmod=0555 dist/${TARGETARCH}/reef /usr/local/bin/reef
# Whoever the server is run as writes here: the owner of the project's files.
COPY --chown=65532:65532 --chmod=1777 deploy/image/data/ /data/
ENV DATABASE_URL=sqlite:/data/reef.db \
    LISTEN=0.0.0.0:8080
WORKDIR /project
VOLUME ["/data"]
EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["reef"]
CMD ["serve"]
