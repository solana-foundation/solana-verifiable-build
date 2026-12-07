FROM --platform=linux/amd64 rust@sha256:f31fa9eaac4e417505e10009786ec0c636558e02dff3fa662cc92c10894ba065

LABEL agave.version="v4.4.2"
RUN apt-get update && apt-get install -qy git gnutls-bin curl ca-certificates
# cargo-build-sbf 4.5.0 matches Agave v4.4.2 scripts/cargo-build-sbf-version.sh
RUN cargo install cargo-build-sbf --version 4.5.0 --locked
# Call cargo build-sbf to trigger installation of platform tools
RUN cargo init temp --edition 2021 && \
    cd temp && \
    cargo build-sbf --tools-version v1.57 && \
    rm -rf temp
WORKDIR /build

CMD /bin/bash
