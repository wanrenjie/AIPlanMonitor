#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
bin="target/release/ai-plan-monitor"
if [[ ! -x "$bin" ]]; then
  echo "请先运行 ./Setup.command。"
  exit 1
fi
exec "$bin"
