# Fledge package registry (EXPERIMENTAL, spec/packages.md). Build from the top of the repository:
#   docker build -f registry/Dockerfile -t fledge-registry .
#   docker run -p 8080:8080 -v fledge-registry:/data fledge-registry
#   docker run --rm -v fledge-registry:/data fledge-registry token alice   # prints a new token once
# Not built or pushed anywhere yet; hosting is the owner's decision.
FROM rust:1-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends clang libsodium-dev libcurl4-openssl-dev libssl-dev \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
RUN CARGO_BUILD_JOBS=4 cargo build --release \
    && ./target/release/fledge build --release registry/main.fdg -o /registry

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends libsodium23 libcurl4 libssl3 ca-certificates \
    && rm -rf /var/lib/apt/lists/* && useradd --system --home /data registry && mkdir -p /data && chown registry /data
COPY --from=build /registry /usr/local/bin/fledge-registry
USER registry
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/fledge-registry"]
CMD ["serve", "--port", "8080", "--data", "/data"]
