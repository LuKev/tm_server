FROM debian:bookworm-slim AS build
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl git patch python3 unzip zip \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY .bazelversion ./
RUN case "$(uname -m)" in \
      x86_64) arch=x86_64; sha=43445203739a7fd4eb28abbbee8803f24998e6259cc618a3323fb32bd7fa4f30 ;; \
      aarch64) arch=arm64; sha=44e20bcd475259869d943fb2e604a3e31a629bc7333d7d77809b853a85c7c9ea ;; \
      *) exit 1 ;; \
    esac && version=$(cat .bazelversion) && \
    curl --retry 3 -fsSL "https://releases.bazel.build/$version/release/bazel-$version-linux-$arch" -o /usr/local/bin/bazel && \
    echo "$sha  /usr/local/bin/bazel" | sha256sum -c - && chmod +x /usr/local/bin/bazel
COPY . .
RUN bazel --batch --host_jvm_args=-Xmx1g build -c opt --jobs=2 //cmd/server:server \
    && cp -L bazel-bin/web/server /out && strip /out

FROM debian:bookworm-slim
WORKDIR /app
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
COPY --from=build /out ./out
COPY --from=build /src/web/models/*.play ./web/models/
RUN mkdir scripts && chown nobody:nogroup scripts
USER nobody
RUN ./out --check-models
CMD ["./out"]
