FROM rust:1.100.1@sha256:d8efef4176c256ac3b3a94cb964ce570e37906df5a818b4e8a0993a886b5932f AS base
WORKDIR /work
# Keep the base compiler usable offline for checkouts that still pin it.
RUN rustup component add rustfmt clippy
RUN rustup toolchain install 1.101.0 --default --profile minimal --component clippy,rustfmt,llvm-tools-preview --target thumbv7em-none-eabi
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
