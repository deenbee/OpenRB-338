#!/bin/bash
set -euo pipefail
source /root/project/parts/gpu/wrapper/run/environment.sh
set -x
make -j"12" GPU_INTERFACE=gpu-2404
make -j"12" install GPU_INTERFACE=gpu-2404 DESTDIR="/root/project/parts/gpu/wrapper/install"
