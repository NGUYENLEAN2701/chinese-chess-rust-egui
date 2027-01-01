#!/usr/bin/env bash
# Đóng gói app cờ tướng + engine Pikafish thành file .deb (Debian/Ubuntu, amd64).
#
# Chạy từ thư mục dự án:   ./packaging/build-deb.sh
# Kết quả:                 dist/co-tuong_<phiên bản>_amd64.deb
# Cài:                     sudo apt install ./dist/co-tuong_<phiên bản>_amd64.deb
#
# Cần: cargo, dpkg-deb, libasound2-dev (âm thanh), ImageMagick (convert) để tạo các cỡ biểu tượng.
# Gói cài app vào /opt/co-tuong (kèm pikafish-engine/), lệnh /usr/bin/co-tuong,
# mục "Cờ tướng" trong menu ứng dụng và biểu tượng.
set -euo pipefail

cd "$(dirname "$0")/.."
NAME=co-tuong
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
ARCH=amd64
ENGINE_DIR=pikafish-engine
ENGINE_BIN=Pikafish-Linux-x86-64-universal
ICON=icon/chinese_chess.ico
# Biểu tượng cửa sổ, được nhúng vào app lúc build (src/main.rs); luôn tạo lại từ file .ico.
ICON_PNG=icon/chinese_chess.png

for f in "$ENGINE_DIR/$ENGINE_BIN" "$ENGINE_DIR/pikafish.nnue" "$ICON"; do
    [[ -f "$f" ]] || { echo "Thiếu file: $f" >&2; exit 1; }
done

# Xuất một cỡ của file .ico: dùng đúng hình vẽ sẵn cho cỡ đó, không có thì thu nhỏ từ hình lớn nhất.
icon_size() {
    local size=$1 out=$2 index
    index=$(identify -format '%w %s\n' "$ICON" | awk -v s="$size" '$1 == s { print $2; exit }')
    if [[ -z "$index" ]]; then
        index=$(identify -format '%w %s\n' "$ICON" | sort -rn | awk 'NR == 1 { print $2 }')
    fi
    convert "${ICON}[$index]" -filter Lanczos -resize "${size}x${size}" -strip "$out"
}

echo "==> Tạo $ICON_PNG từ $ICON"
icon_size 256 "$ICON_PNG"

echo "==> Build bản release"
cargo build --release

BUILD=$(mktemp -d)
trap 'rm -rf "$BUILD"' EXIT
PKG="$BUILD/$NAME"
mkdir -p "$PKG/DEBIAN" "$PKG/opt/$NAME/$ENGINE_DIR" "$PKG/usr/bin" \
         "$PKG/usr/share/applications" "$PKG/usr/share/doc/$NAME"

echo "==> Chép app và engine"
install -m755 target/release/co_tuong "$PKG/opt/$NAME/co_tuong"
strip "$PKG/opt/$NAME/co_tuong" || true
install -m755 "$ENGINE_DIR/$ENGINE_BIN" "$PKG/opt/$NAME/$ENGINE_DIR/"
install -m644 "$ENGINE_DIR/pikafish.nnue" "$PKG/opt/$NAME/$ENGINE_DIR/"
[[ -f "$ENGINE_DIR/AUTHORS" ]] && install -m644 "$ENGINE_DIR/AUTHORS" "$PKG/opt/$NAME/$ENGINE_DIR/"
ln -s "../../opt/$NAME/co_tuong" "$PKG/usr/bin/$NAME"

echo "==> Biểu tượng và mục menu"
for s in 16 32 48 64 128 256; do
    d="$PKG/usr/share/icons/hicolor/${s}x${s}/apps"
    mkdir -p "$d"
    icon_size "$s" "$d/$NAME.png"
    chmod 644 "$d/$NAME.png"
done
cat > "$PKG/usr/share/applications/$NAME.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Cờ tướng
GenericName=Chinese Chess
Comment=Chơi, phân tích, chấm điểm ván cờ tướng với engine Pikafish và lưu ván Ziga
Exec=co-tuong
Icon=co-tuong
Terminal=false
Categories=Game;BoardGame;
Keywords=xiangqi;co tuong;cờ tướng;chess;pikafish;
StartupWMClass=co-tuong
EOF
chmod 644 "$PKG/usr/share/applications/$NAME.desktop"

echo "==> Tài liệu và giấy phép"
gzip -9n -c README.md > "$PKG/usr/share/doc/$NAME/README.md.gz"
cat > "$PKG/usr/share/doc/$NAME/copyright" <<'EOF'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: co-tuong
Comment: Ứng dụng cờ tướng viết bằng Rust + egui, đóng gói kèm engine Pikafish.

Files: opt/co-tuong/co_tuong
Copyright: GreenWolf
License: các điều khoản do tác giả quyết định (dự án chưa có file LICENSE).

Files: opt/co-tuong/pikafish-engine/*
Copyright: the Pikafish developers (xem opt/co-tuong/pikafish-engine/AUTHORS)
License: GPL-3+
 Pikafish là phần mềm tự do theo GNU General Public License phiên bản 3 hoặc mới hơn.
 Mã nguồn: https://github.com/official-pikafish/Pikafish
 Toàn văn giấy phép trên Debian: /usr/share/common-licenses/GPL-3
EOF
chmod 644 "$PKG/usr/share/doc/$NAME/"*

echo "==> Thông tin gói"
# Thư viện liên kết trực tiếp (dpkg-shlibdeps), cộng các thư viện đồ hoạ mà winit/glow
# nạp lúc chạy (dlopen) nên dpkg-shlibdeps không thấy.
SHLIBS="libc6, libgcc-s1, libasound2t64 | libasound2"
if command -v dpkg-shlibdeps >/dev/null; then
    mkdir -p "$BUILD/shl/debian"
    printf 'Source: %s\n\nPackage: %s\nArchitecture: %s\n' "$NAME" "$NAME" "$ARCH" > "$BUILD/shl/debian/control"
    SHLIBS=$(cd "$BUILD/shl" && dpkg-shlibdeps -O "$PKG/opt/$NAME/co_tuong" \
        "$PKG/opt/$NAME/$ENGINE_DIR/$ENGINE_BIN" 2>/dev/null | sed 's/^shlibs:Depends=//')
fi
SIZE=$(du -sk --exclude=DEBIAN "$PKG" | cut -f1)
cat > "$PKG/DEBIAN/control" <<EOF
Package: $NAME
Version: $VERSION
Section: games
Priority: optional
Architecture: $ARCH
Maintainer: GreenWolf
Installed-Size: $SIZE
Depends: $SHLIBS, libgl1, libegl1, libxkbcommon0, libx11-6, libxcursor1, libxrandr2, libxi6, libwayland-client0, libwayland-egl1
Recommends: xdg-desktop-portal-gtk | xdg-desktop-portal, google-chrome-stable | chromium
Homepage: https://github.com/official-pikafish/Pikafish
Description: Cờ tướng (xiangqi) với engine Pikafish
 Ứng dụng chơi và phân tích cờ tướng viết bằng Rust + egui: chơi với máy,
 máy đấu máy, gợi ý, duyệt và chấm điểm các nước đi, nhật ký nước đi dạng cây
 có nhánh, biên bản ván đấu, thư viện cờ chessdb.cn, luật chiếu mãi /
 bắt mãi, nhạc nền và hiệu ứng, chơi trên Ziga và tự lưu ván (cần Chrome hoặc Chromium). Đóng gói kèm engine Pikafish (GPL-3) và file mạng NNUE.
EOF

mkdir -p dist
OUT="dist/${NAME}_${VERSION}_${ARCH}.deb"
dpkg-deb --root-owner-group -Zxz --build "$PKG" "$OUT"
echo "==> Xong: $OUT"
echo "    Cài bằng: sudo apt install ./$OUT"
