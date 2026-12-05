FROM rust:1.100.1@sha256:81a87d0b3d296888fc77f27fa8cd09a17b211a77f029254cbd6e67d148ec4539 AS base
WORKDIR /work
RUN rustup component add clippy rustfmt llvm-tools-preview && rustup target add thumbv7em-none-eabi
RUN useradd --create-home --uid 1000 --shell /bin/bash dev

FROM base AS browser-tests
ENV PLAYWRIGHT_BROWSERS_PATH=/opt/browsers
COPY browser-requirements.txt /tmp/browser-requirements.txt
RUN apt-get update && apt-get install -y --no-install-recommends python3-venv \
    && python3 -m venv /opt/browser-tests \
    && /opt/browser-tests/bin/pip install --no-cache-dir -r /tmp/browser-requirements.txt \
    && /opt/browser-tests/bin/python -m playwright install --with-deps chromium firefox webkit \
    && chmod -R a+rX /opt/browsers \
    && rm -rf /var/lib/apt/lists/*

FROM base AS dev
