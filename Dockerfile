FROM node:26-alpine AS ui
ARG VITE_APP_VERSION
WORKDIR /app
RUN npm install --global corepack@0.37.0 && corepack enable
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY ui/package.json ./ui/
RUN pnpm install --frozen-lockfile
COPY ui ./ui
RUN VITE_APP_VERSION="$VITE_APP_VERSION" pnpm --filter ui build

FROM rust:1.100-alpine3.24 AS api
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY api/Cargo.toml ./api/
RUN mkdir -p api/src \
    && touch api/src/lib.rs \
    && cargo build --release --locked \
    && rm -rf api/src
COPY api/src ./api/src
COPY api/migrations ./api/migrations
COPY --from=ui /app/ui/dist ./ui/dist
RUN cargo build --release --locked \
    && addgroup -S -g 10001 app \
    && adduser -S -u 10001 -G app -H app \
    && mkdir -p /data \
    && chown app:app /data

FROM scratch
# HTTPS feeds need a certificate store for rustls to verify against.
COPY --from=api /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=api /etc/passwd /etc/passwd
COPY --from=api /etc/group /etc/group
COPY --from=api /app/target/release/api /usr/local/bin/api
COPY --from=api --chown=10001:10001 /data /data
WORKDIR /data
USER app
EXPOSE 3000
CMD ["/usr/local/bin/api"]
