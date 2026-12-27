# Árbitros del motor en Rust: pyHanko con las versiones de eSign, Poppler, qpdf, un token de software, y para Office
# Apache POI y lxml.
FROM maven:3.9-eclipse-temurin-17 AS poi
COPY rust/pruebas/poi/pom.xml /poi/
RUN mvn -q -f /poi/pom.xml dependency:copy-dependencies -DoutputDirectory=/poi/jars

FROM python:3.11-slim
RUN apt-get update && apt-get install -y --no-install-recommends default-jdk-headless softhsm2 poppler-utils qpdf \
  && rm -rf /var/lib/apt/lists/*
COPY requirements.txt /tmp/
RUN pip install --no-cache-dir --require-hashes -r /tmp/requirements.txt && pip install --no-cache-dir lxml==6.0.2
COPY --from=poi /poi/jars /poi
