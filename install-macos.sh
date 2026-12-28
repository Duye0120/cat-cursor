#!/usr/bin/env bash
set -euo pipefail

REPO="Duye0120/cat-cursor"
REQUESTED_VERSION=""
RESET_PERMISSIONS=0
GITHUB_PROXY="${GITHUB_PROXY:-}"
API_JSON=""
SWAP_IN_PROGRESS=0
TARGET_APP=""
NEW_APP=""
BAK_APP=""

for arg in "$@"; do
  case "$arg" in
    --reset-permissions)
      RESET_PERMISSIONS=1
      ;;
    -*)
      echo "错误：未知参数：${arg}（支持可选版本号如 v0.0.12，以及 --reset-permissions）" >&2
      exit 1
      ;;
    *)
      if [ -n "$REQUESTED_VERSION" ]; then
        echo "错误：检测到多个版本号参数：${REQUESTED_VERSION} 与 ${arg}" >&2
        exit 1
      fi
      REQUESTED_VERSION="$arg"
      ;;
  esac
done

if [ -n "${OSTYPE:-}" ]; then
  case "$OSTYPE" in
    darwin*) ;;
    *)
      echo "错误：此安装脚本仅适用于 macOS。" >&2
      exit 1
      ;;
  esac
fi

scutil_proxy_value() {
  local output="$1"
  local key="$2"
  printf '%s\n' "$output" \
    | grep -E "^[[:space:]]*${key}[[:space:]]*:" \
    | head -n 1 \
    | sed -E "s/^[[:space:]]*${key}[[:space:]]*:[[:space:]]*//; s/[[:space:]]*$//" \
    || true
}

format_proxy_host() {
  local host="$1"
  case "$host" in
    \[*\]) printf '%s' "$host" ;;
    *:*) printf '[%s]' "$host" ;;
    *) printf '%s' "$host" ;;
  esac
}

setup_macos_system_proxy() {
  if [ -n "${GITHUB_PROXY:-}" ] \
    || [ -n "${https_proxy:-}" ] \
    || [ -n "${HTTPS_PROXY:-}" ] \
    || [ -n "${http_proxy:-}" ] \
    || [ -n "${HTTP_PROXY:-}" ] \
    || [ -n "${all_proxy:-}" ] \
    || [ -n "${ALL_PROXY:-}" ]; then
    return 0
  fi

  if ! command -v scutil >/dev/null 2>&1; then
    return 0
  fi

  local proxy_info
  proxy_info="$(scutil --proxy 2>/dev/null || true)"
  if [ -z "$proxy_info" ]; then
    return 0
  fi

  local https_enable https_host https_port
  local http_enable http_host http_port
  local socks_enable socks_host socks_port
  local detected_proxy=""

  https_enable="$(scutil_proxy_value "$proxy_info" "HTTPSEnable")"
  if [ "$https_enable" = "1" ]; then
    https_host="$(scutil_proxy_value "$proxy_info" "HTTPSProxy")"
    https_port="$(scutil_proxy_value "$proxy_info" "HTTPSPort")"
    if [ -n "$https_host" ] && [ -n "$https_port" ]; then
      https_host="$(format_proxy_host "$https_host")"
      export https_proxy="http://${https_host}:${https_port}"
      detected_proxy="$https_proxy"
    fi
  fi

  http_enable="$(scutil_proxy_value "$proxy_info" "HTTPEnable")"
  if [ "$http_enable" = "1" ]; then
    http_host="$(scutil_proxy_value "$proxy_info" "HTTPProxy")"
    http_port="$(scutil_proxy_value "$proxy_info" "HTTPPort")"
    if [ -n "$http_host" ] && [ -n "$http_port" ]; then
      http_host="$(format_proxy_host "$http_host")"
      export http_proxy="http://${http_host}:${http_port}"
      if [ -z "$detected_proxy" ]; then
        detected_proxy="$http_proxy"
      fi
    fi
  fi

  if [ -z "$detected_proxy" ]; then
    socks_enable="$(scutil_proxy_value "$proxy_info" "SOCKSEnable")"
    if [ "$socks_enable" = "1" ]; then
      socks_host="$(scutil_proxy_value "$proxy_info" "SOCKSProxy")"
      socks_port="$(scutil_proxy_value "$proxy_info" "SOCKSPort")"
      if [ -n "$socks_host" ] && [ -n "$socks_port" ]; then
        socks_host="$(format_proxy_host "$socks_host")"
        export all_proxy="socks5h://${socks_host}:${socks_port}"
        detected_proxy="$all_proxy"
      fi
    fi
  fi

  if [ -n "$detected_proxy" ]; then
    echo "检测到 macOS 系统代理，已自动启用：${detected_proxy}"
  fi
}

setup_macos_system_proxy

extract_sha256_from_json() {
  local json="$1"
  local tag="$2"
  local asset_name="CatCursor-${tag}-macos-universal.zip"
  local flat="${json//$'\n'/ }"
  flat="${flat//$'\r'/ }"
  # 按 '}' 分段，确保 uploader 之后的 digest 与同资产的 browser_download_url 落在同一段
  local segment
  segment="$(printf '%s\n' "$flat" | sed 's/}/}\
/g' | grep -F '"browser_download_url"' | grep -F "/${asset_name}\"" | head -n 1 || true)"
  if [ -z "$segment" ]; then
    return 0
  fi
  printf '%s\n' "$segment" \
    | grep -Eo '"digest"[[:space:]]*:[[:space:]]*"sha256:[0-9a-fA-F]{64}"' \
    | head -n 1 \
    | sed -E 's/.*"sha256:([0-9a-fA-F]{64})"$/\1/' \
    | tr 'A-F' 'a-f' || true
}

if [ -n "$REQUESTED_VERSION" ]; then
  VER_NO_V="${REQUESTED_VERSION#v}"
  if ! printf '%s\n' "$VER_NO_V" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
    echo "错误：版本号格式无效：${REQUESTED_VERSION}（示例：v0.0.11）" >&2
    exit 1
  fi
  TAG="v${VER_NO_V}"
  DOWNLOAD_URL="https://github.com/${REPO}/releases/download/${TAG}/CatCursor-${TAG}-macos-universal.zip"
  # 尝试从官方 GitHub API 读取资产 digest（不经过 GITHUB_PROXY）
  API_JSON="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/tags/${TAG}" 2>/dev/null || true)"
else
  echo "正在获取 CatCursor 最新版本信息..."
  API_URL="https://api.github.com/repos/${REPO}/releases/latest"
  if ! API_JSON="$(curl -fsSL "$API_URL")"; then
    echo "错误：获取最新版本信息失败，请检查网络连接，或指定版本号重试：" >&2
    echo "  curl -fsSL https://raw.githubusercontent.com/${REPO}/main/install-macos.sh | bash -s -- v0.0.11" >&2
    exit 1
  fi

  TAG="$(printf '%s\n' "$API_JSON" | grep -Eo '"tag_name"[[:space:]]*:[[:space:]]*"[^"]*"' | head -n 1 | sed -E 's/.*"([^"]*)"$/\1/' || true)"
  DOWNLOAD_URL="$(printf '%s\n' "$API_JSON" | grep -Eo '"browser_download_url"[[:space:]]*:[[:space:]]*"[^"]*CatCursor-v[^"]*-macos-universal\.zip"' | head -n 1 | sed -E 's/.*"([^"]*)"$/\1/' || true)"

  if [ -z "$TAG" ] || [ -z "$DOWNLOAD_URL" ]; then
    echo "错误：未能从 GitHub Release 中解析到 macOS 安装包（CatCursor-v*-macos-universal.zip）。" >&2
    exit 1
  fi
fi

FINAL_URL="$DOWNLOAD_URL"
if [ -n "$GITHUB_PROXY" ]; then
  PROXY_PREFIX="${GITHUB_PROXY%/}"
  FINAL_URL="${PROXY_PREFIX}/${DOWNLOAD_URL}"
fi

# 获取官方 SHA-256 校验值（优先 API digest，缺失则直连官方 .zip.sha256，绝不经过 GITHUB_PROXY）
EXPECTED_SHA256=""
if [ -n "$API_JSON" ]; then
  EXPECTED_SHA256="$(extract_sha256_from_json "$API_JSON" "$TAG")"
fi

if [ -z "$EXPECTED_SHA256" ]; then
  OFFICIAL_SHA256_URL="https://github.com/${REPO}/releases/download/${TAG}/CatCursor-${TAG}-macos-universal.zip.sha256"
  RAW_SHA256="$(curl -fsSL "$OFFICIAL_SHA256_URL" 2>/dev/null || true)"
  if [ -n "$RAW_SHA256" ]; then
    EXPECTED_SHA256="$(printf '%s\n' "$RAW_SHA256" | grep -Eo '[0-9a-fA-F]{64}' | head -n 1 | tr 'A-F' 'a-f' || true)"
  fi
fi

if [ -n "$GITHUB_PROXY" ] && [ -z "$EXPECTED_SHA256" ]; then
  echo "错误：已启用 GITHUB_PROXY，但未能从官方 GitHub 获取 SHA-256 校验值，出于安全考虑已中止安装。" >&2
  exit 1
fi

TMP_DIR="$(mktemp -d)"
cleanup() {
  if [ "${SWAP_IN_PROGRESS:-0}" -eq 1 ] && [ ! -e "${TARGET_APP:-}" ] && [ -e "${BAK_APP:-}" ]; then
    mv "$BAK_APP" "$TARGET_APP" 2>/dev/null || true
  fi
  if [ -n "${NEW_APP:-}" ] && [ -e "$NEW_APP" ]; then
    rm -rf "$NEW_APP"
  fi
  rm -rf "${TMP_DIR:-}"
}
trap cleanup EXIT

ZIP_PATH="$TMP_DIR/CatCursor.zip"
EXTRACT_DIR="$TMP_DIR/extracted"

echo "正在下载 CatCursor ${TAG}..."
echo "下载地址：${FINAL_URL}"
if ! curl -fL --progress-bar "$FINAL_URL" -o "$ZIP_PATH"; then
  echo "错误：下载安装包失败。若直连 GitHub 较慢或超时，可设置 GITHUB_PROXY 镜像前缀后重试。" >&2
  exit 1
fi

ACTUAL_SHA256="$(shasum -a 256 "$ZIP_PATH" | sed -E 's/^([0-9a-fA-F]{64}).*/\1/' | tr 'A-F' 'a-f')"
if [ -n "$EXPECTED_SHA256" ]; then
  echo "正在校验安装包 SHA-256..."
  if [ "$ACTUAL_SHA256" != "$EXPECTED_SHA256" ]; then
    echo "错误：安装包 SHA-256 校验失败，已中止安装！" >&2
    echo "  期望：${EXPECTED_SHA256}" >&2
    echo "  实际：${ACTUAL_SHA256}" >&2
    exit 1
  fi
  echo "SHA-256 校验通过：${ACTUAL_SHA256}"
else
  echo "提示：未获取到该版本的官方 SHA-256 摘要，跳过校验继续安装。"
fi

echo "正在解压安装包..."
mkdir -p "$EXTRACT_DIR"
ditto -xk "$ZIP_PATH" "$EXTRACT_DIR"

SOURCE_APP="$EXTRACT_DIR/CatCursor.app"
if [ ! -d "$SOURCE_APP" ]; then
  echo "错误：解压后未找到 CatCursor.app，安装包可能不完整。" >&2
  exit 1
fi

# 优先安装到 /Applications；无写权限时自动回退到 $HOME/Applications
if [ -d "/Applications" ] && [ -w "/Applications" ] && { [ ! -e "/Applications/CatCursor.app" ] || [ -w "/Applications/CatCursor.app" ]; }; then
  INSTALL_DIR="/Applications"
else
  INSTALL_DIR="$HOME/Applications"
  mkdir -p "$INSTALL_DIR"
fi

TARGET_APP="${INSTALL_DIR}/CatCursor.app"
NEW_APP="${INSTALL_DIR}/CatCursor.app.new"
BAK_APP="${INSTALL_DIR}/CatCursor.app.bak"
echo "正在安装到：${TARGET_APP}"

# 先拷贝新版到同目录临时路径并清除隔离属性，确认成功后再替换旧版
rm -rf "$NEW_APP"
if ! ditto "$SOURCE_APP" "$NEW_APP"; then
  rm -rf "$NEW_APP"
  echo "错误：复制新版本失败，已保留原版本不变。" >&2
  exit 1
fi

# 清除隔离属性，避免 Gatekeeper 误报「已损坏，无法打开」
xattr -cr "$NEW_APP" 2>/dev/null || true

# 关闭正在运行的旧版 CatCursor
pkill -x CatCursor 2>/dev/null || true
sleep 0.5

# 原子替换旧版，失败自动回滚 .bak
HAD_OLD=0
if [ -e "$TARGET_APP" ]; then
  rm -rf "$BAK_APP"
  mv "$TARGET_APP" "$BAK_APP"
  HAD_OLD=1
  SWAP_IN_PROGRESS=1
fi

if ! mv "$NEW_APP" "$TARGET_APP"; then
  if [ "$HAD_OLD" -eq 1 ] && [ -e "$BAK_APP" ]; then
    mv "$BAK_APP" "$TARGET_APP" 2>/dev/null || true
  fi
  SWAP_IN_PROGRESS=0
  rm -rf "$NEW_APP"
  echo "错误：替换 ${TARGET_APP} 失败，已自动恢复旧版本。" >&2
  exit 1
fi

SWAP_IN_PROGRESS=0
if [ "$HAD_OLD" -eq 1 ]; then
  rm -rf "$BAK_APP"
fi

# 仅在显式传入 --reset-permissions 时清理旧 TCC 权限，避免影响固定自签版本的跨版本权限保留
if [ "$RESET_PERMISSIONS" -eq 1 ]; then
  echo "正在重置 CatCursor 的辅助功能与输入监控权限..."
  tccutil reset Accessibility com.duye0120.catcursor 2>/dev/null || true
  tccutil reset ListenEvent com.duye0120.catcursor 2>/dev/null || true
  echo "权限已重置，请在弹窗提示或「系统设置 → 隐私与安全性」中重新授权。"
fi

# 启动小猫
open "$TARGET_APP"

echo ""
echo "CatCursor ${TAG} 安装成功！"
echo "安装路径：${TARGET_APP}"
echo ""
echo "温馨提示："
echo "1. 小猫已自动启动，可在屏幕顶部菜单栏找到 CatCursor 图标。"
echo "2. 固定签名版本后续覆盖升级会保留已有权限；若首次使用或从旧临时签名升级后权限不生效，可在设置页点击「一键重置权限」，或重跑安装命令时加上 --reset-permissions。"
