# Árbitros de la firma en Rust: pyHanko con las versiones de eSign, Poppler y qpdf, y un token de software.
FROM python:3.11-slim
RUN apt-get update && apt-get install -y --no-install-recommends softhsm2 poppler-utils qpdf && rm -rf /var/lib/apt/lists/*
COPY requirements.txt /tmp/
RUN pip install --no-cache-dir --require-hashes -r /tmp/requirements.txt
