#!/usr/bin/env bash
set -e

# ==============================================================================
# Living Pixel World - 一步到位运行脚本
# ==============================================================================

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

MODE="${1:-client}"
# Keep the pre-sync v3 world separate from runtime/save version 8.
DEFAULT_SAVE="${LPW_SAVE_BASE:-saves/valley-v09}"

show_help() {
    echo "使用方式: ./run.sh [模式] [附加参数...]"
    echo "0.9 默认存档: ${DEFAULT_SAVE}；可用 --save 或 LPW_SAVE_BASE 指定其他路径。"
    echo ""
    echo "模式选项:"
    echo "  client (默认)   启动原生图形窗口客户端 (minifb 像素画面)"
    echo "  client-audio    启动带音频的原生图形客户端"
    echo "  cli             启动命令行交互模式 (Agent / JSON 协议 shell)"
    echo "  smoke           运行烟测 (smoke test) 场景并校验不变量"
    echo "  test            运行全套测试 (cargo test 与 cargo fmt 校验)"
    echo "  build           仅编译所有组件 (client, cli, 核心库)"
    echo ""
    echo "示例:"
    echo "  ./run.sh                     # 启动客户端 (已有存档则自动加载，无存档则新建)"
    echo "  ./run.sh client --new        # 明确创建新世界并启动客户端"
    echo "  ./run.sh client --scale2     # 以 2 倍窗口尺寸启动客户端"
    echo "  ./run.sh client-audio        # 启用环境音效启动客户端"
    echo "  ./run.sh cli shell           # 进入交互式命令行 shell"
    echo "  ./run.sh smoke               # 执行回归烟测"
    echo "  ./run.sh test                # 执行测试套件"
}

case "$MODE" in
    client)
        shift 2>/dev/null || true
        mkdir -p saves captures
        echo "=== 正在启动原生图形客户端 ==="

        echo "0.9 默认存档: ${DEFAULT_SAVE}；旧 saves/valley 不会被自动加载或覆盖。"
        # Defaults precede user arguments so an explicit --save/--seed still wins.
        cargo run --release --locked --manifest-path apps/world_client/Cargo.toml -- --seed 42 --size 1024 --radius 0 --save "$DEFAULT_SAVE" "$@"
        ;;

    client-audio)
        shift 2>/dev/null || true
        mkdir -p saves captures
        echo "=== 正在启动原生图形客户端 (启用音频) ==="
        echo "0.9 默认存档: ${DEFAULT_SAVE}；旧 saves/valley 不会被自动加载或覆盖。"
        cargo run --release --locked --manifest-path apps/world_client/Cargo.toml --features audio -- --seed 42 --size 1024 --radius 0 --save "$DEFAULT_SAVE" "$@"
        ;;

    cli)
        shift 2>/dev/null || true
        SUBCOMMAND="${1:-shell}"
        if [ "$SUBCOMMAND" = "shell" ]; then
            shift 2>/dev/null || true
            echo "=== 启动交互式 CLI Shell (输入 status, quit 等，详见 docs/PROTOCOL.md) ==="
            cargo run --release --locked --offline -p world_cli -- shell --seed 42 --size 1024 --radius 0 "$@"
        else
            cargo run --release --locked --offline -p world_cli -- "$SUBCOMMAND" "$@"
        fi
        ;;

    smoke)
        echo "=== 运行烟测验收场景 ==="
        cargo run --release --locked --offline -p world_cli -- run examples/smoke.lpw --size 1024 --radius 0
        ;;

    test)
        echo "=== 运行代码格式校验 ==="
        cargo fmt --all -- --check
        echo "=== 运行单元与集成测试 ==="
        cargo test --workspace --locked --offline
        ;;

    build)
        echo "=== 编译核心组件与 CLI ==="
        cargo build --release --locked --offline -p world_cli
        echo "=== 编译原生客户端 ==="
        cargo build --release --manifest-path apps/world_client/Cargo.toml
        ;;

    -h|--help|help)
        show_help
        ;;

    *)
        echo "未知指令: $MODE"
        show_help
        exit 1
        ;;
esac
