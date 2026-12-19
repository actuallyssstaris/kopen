FROM rust:1.100-alpine@sha256:18f976945a72e7862f00f6aa3b3c96e4abb0db4316dbb098498b0eb1b936c915 AS build

RUN apk add --no-cache build-base \
    && mkdir -p /empty

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
# Dependencies get their own layer, so code changes skip rebuilding them.
RUN mkdir src && echo "fn main() {}" > src/main.rs \
    && cargo build --release --locked \
    && rm -rf src target/release/deps/kopen-* target/release/kopen*
COPY src ./src
RUN touch src/main.rs && cargo build --release --locked

# Adobe loans: libgourou's acsmdownloader, adept_activate and adept_loan_mgt,
# built from source as static binaries. adept_remove is not built.
FROM alpine:3.22 AS adept

ARG LIBGOUROU=e331b86b10587cc9a990ae9a155bd1619a5ee1a5
ARG UPDFPARSER=6060d123441a06df699eb275ae5ffdd50409b8f3

# OpenSSL and curl from source: libgourou needs OpenSSL's legacy provider,
# which only a build without loadable modules can put inside a static binary.
RUN apk add --no-cache build-base git bash cmake perl linux-headers zlib-dev zlib-static

WORKDIR /build
RUN git clone --depth 1 -b openssl-3.5.4 https://github.com/openssl/openssl.git && cd openssl \
    && ./Configure linux-x86_64 no-shared no-module no-tests no-docs --prefix=/opt/ssl --libdir=lib --openssldir=/etc/ssl \
    && make -j"$(nproc)" && make install_sw
RUN git clone --depth 1 -b curl-8_17_0 https://github.com/curl/curl.git && cd curl \
    && cmake -B b -DBUILD_SHARED_LIBS=OFF -DBUILD_CURL_EXE=OFF -DOPENSSL_ROOT_DIR=/opt/ssl -DOPENSSL_USE_STATIC_LIBS=ON \
       -DCURL_USE_LIBPSL=OFF -DUSE_NGHTTP2=OFF -DUSE_LIBIDN2=OFF -DCURL_BROTLI=OFF -DCURL_ZSTD=OFF -DCURL_USE_LIBSSH2=OFF \
       -DCURL_DISABLE_LDAP=ON -DENABLE_CURL_MANUAL=OFF -DBUILD_LIBCURL_DOCS=OFF -DBUILD_TESTING=OFF \
       -DCURL_CA_BUNDLE=/etc/ssl/certs/ca-certificates.crt -DCURL_CA_PATH=none -DCMAKE_INSTALL_PREFIX=/opt/curl \
    && cmake --build b -j && cmake --install b
RUN git clone https://github.com/zeux/pugixml.git && cd pugixml && git checkout v1.15 \
    && cmake -B b -DBUILD_SHARED_LIBS=OFF && cmake --build b -j && cmake --install b
RUN git clone https://github.com/nih-at/libzip.git && cd libzip && git checkout v1.11.4 \
    && cmake -B b -DBUILD_SHARED_LIBS=OFF -DENABLE_BZIP2=OFF -DENABLE_LZMA=OFF -DENABLE_ZSTD=OFF -DENABLE_OPENSSL=OFF \
       -DENABLE_GNUTLS=OFF -DENABLE_MBEDTLS=OFF -DBUILD_TOOLS=OFF -DBUILD_REGRESS=OFF -DBUILD_EXAMPLES=OFF -DBUILD_DOC=OFF \
    && cmake --build b -j && cmake --install b
RUN git clone https://forge.soutade.fr/soutade/libgourou.git && cd libgourou && git checkout $LIBGOUROU \
    && mkdir lib && git clone https://forge.soutade.fr/soutade/uPDFParser.git lib/updfparser \
    && cd lib/updfparser && git checkout $UPDFPARSER && make BUILD_STATIC=1 BUILD_SHARED=0
RUN cd libgourou && make BUILD_STATIC=1 BUILD_SHARED=0 BUILD_UTILS=0 \
    && cd utils && make ROOT=/build/libgourou STATIC_UTILS=1 CPPFLAGS="-I/opt/ssl/include -I/opt/curl/include" \
       LDFLAGS="-static -L/build/libgourou -L/opt/curl/lib -L/opt/ssl/lib -L/usr/local/lib -lcurl -lzip -lpugixml -lssl -lcrypto -lz -pthread" \
       acsmdownloader adept_activate adept_loan_mgt \
    && strip acsmdownloader adept_activate adept_loan_mgt && mkdir /out && cp acsmdownloader adept_activate adept_loan_mgt /out/

FROM python:3.15-slim-bookworm@sha256:96599df822d0e1c6bb700014a05c7f3c8cabc6e0f7ff3c4f9f69cee033b4b5d9 AS conversion

RUN apt-get update \
    && apt-get install -y --no-install-recommends p7zip-full \
    && rm -rf /var/lib/apt/lists/*

COPY docker/requirements.txt /tmp/requirements.txt
COPY docker/qt-stub /usr/local/lib/python3.15/site-packages/

RUN pip install --no-cache-dir --no-deps -r /tmp/requirements.txt \
    && pip install --no-cache-dir --no-deps \
        "https://github.com/ciromattia/kcc/archive/ae8079212bc0b3d6f65b0a734c84f9ae68ddc724.tar.gz#sha256=35fa3bf2b40fd715482d7ed212d349a66e7b17d92ae91ee7a9503214561c445c" \
    && find /usr/local/lib/python3.15 -name "__pycache__" -prune -exec rm -rf {} + \
    && rm -f /tmp/requirements.txt

COPY --from=build /src/target/release/kopen /usr/local/bin/kopen
COPY --from=adept /out/ /usr/local/bin/
COPY --from=build /empty /library

WORKDIR /app
ENV LIBRARY_PATH=/library \
    PUBLIC_URL=http://localhost:3000 \
    RUST_LOG=info \
    KCC_BIN=kcc-c2e \
    PYTHONUNBUFFERED=1

EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD ["/usr/local/bin/kopen", "--health"]

ENTRYPOINT ["/usr/local/bin/kopen"]

FROM gcr.io/distroless/static-debian12@sha256:d75cdd72874d4790092fcb1b058493ecf6bb5bf2b2b897045b00ff01d91843f2 AS runtime

COPY --from=build /src/target/release/kopen /usr/local/bin/kopen
COPY --from=adept /out/ /usr/local/bin/
COPY --from=build /empty /library

WORKDIR /app
ENV LIBRARY_PATH=/library \
    PUBLIC_URL=http://localhost:3000 \
    RUST_LOG=info

EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD ["/usr/local/bin/kopen", "--health"]

ENTRYPOINT ["/usr/local/bin/kopen"]
