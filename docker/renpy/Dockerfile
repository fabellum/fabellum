FROM rust:bookworm

RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    bzip2 fonts-dejavu-core libasound2-dev libegl1 libfontconfig1 libgl1 \
    libgl1-mesa-dri libgles2 libglx-mesa0 libpulse0 libx11-6 libxcursor1 \
    libxext6 libxi6 libxinerama1 libxrandr2 libxrender1 libxss1 libxxf86vm1 \
    libxkbcommon0 xauth xvfb && rm -rf /var/lib/apt/lists/*

WORKDIR /src
ENV CARGO_BUILD_JOBS=2 FBL_BUILD_CACHE=/tmp/game-cache LIBGL_ALWAYS_SOFTWARE=1
COPY Cargo.toml Cargo.lock LICENSE LICENSE-OUTPUT ./
COPY crates/ crates/
COPY examples/hello.fbl examples/branching.fbl examples/
RUN cargo test --locked -p fabellum-cli --test cli_e2e --features e2e \
    scenarios::parity::comparison_controls:: -- --test-threads=1

COPY docker/renpy/run.sh /usr/local/bin/renpy-tests
ENTRYPOINT ["bash", "/usr/local/bin/renpy-tests"]
CMD ["compare"]
