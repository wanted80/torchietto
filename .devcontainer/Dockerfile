FROM rust:1.100.1@sha256:df62ac7989cb1de3fe91497ed50fdb5148534baafcb75bdabef0a5f7b965f7a2 AS base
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
