# SPDX-License-Identifier: Apache-2.0
# Speaks, checks and packs the coach's voice. Needs an NVIDIA GPU with some GB.
FROM python:3.12-slim
RUN apt-get update && apt-get install -y --no-install-recommends opus-tools libsndfile1 && rm -rf /var/lib/apt/lists/*
RUN pip install --no-cache-dir torch==2.14.0 --index-url https://download.pytorch.org/whl/cu130 \
 && pip install --no-cache-dir transformers==4.57.3 librosa==1.0.1 scipy==1.18.1 soundfile==0.14.0 \
 pyloudnorm==0.2.0 \
 && pip install --no-cache-dir spacy num2words loguru addict regex \
 https://github.com/explosion/spacy-models/releases/download/en_core_web_sm-3.8.0/en_core_web_sm-3.8.0-py3-none-any.whl \
 && pip install --no-cache-dir --no-deps kokoro==0.9.4 misaki==0.9.4
ENV HF_HUB_OFFLINE=1 TRANSFORMERS_VERBOSITY=error
WORKDIR /src
