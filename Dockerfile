FROM docker.io/library/rust:1-slim-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src src
RUN cargo build --locked --profile dist

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /app/target/dist/vid-eds-mcp /usr/local/bin/
USER 65532:65532
ENV VID_EDS_BIND=0.0.0.0:8081
EXPOSE 8081
ENTRYPOINT ["/usr/local/bin/vid-eds-mcp"]
CMD ["serve"]
