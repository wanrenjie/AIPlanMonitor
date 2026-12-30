#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
if ! command -v cargo >/dev/null 2>&1; then
  echo "未找到 Rust。请先安装 Rust 和 Xcode Command Line Tools。"
  echo "https://rustup.rs/"
  exit 1
fi
echo "正在编译 AI Plan Monitor..."
cargo build --locked --release
echo "编译完成。运行 ./Start.command 打开窗口。"
