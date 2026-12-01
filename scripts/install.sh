#!/bin/sh
# Cài Workbee cho người dùng hiện tại; chỉ hỏi sudo khi máy thiếu gói hệ thống:
#   curl -fsSL https://github.com/chinhanxt/workbee/releases/latest/download/install.sh | sh
# Chạy lại để cập nhật. Gỡ: workbee uninstall.
# Biến: WORKBEE_VERSION (vd v0.2.0; trống = mới nhất), WORKBEE_PREFIX (mặc định ~/.local),
#       WORKBEE_RELEASE_BASE, WORKBEE_OS_RELEASE, WORKBEE_SKIP_INTEGRATION, WORKBEE_TTY,
#       WORKBEE_NAUTILUS_DIRS (chỉ dùng khi test).
set -eu

ASSET=workbee-x86_64-linux.tar.gz
REPO_URL=https://github.com/chinhanxt/workbee/releases
PREFIX="${WORKBEE_PREFIX:-$HOME/.local}"
OS_RELEASE="${WORKBEE_OS_RELEASE:-/etc/os-release}"
if [ -n "${WORKBEE_RELEASE_BASE:-}" ]; then
    BASE="$WORKBEE_RELEASE_BASE"
elif [ -n "${WORKBEE_VERSION:-}" ]; then
    BASE="$REPO_URL/download/$WORKBEE_VERSION"
else
    BASE="$REPO_URL/latest/download"
fi

fail() {
    printf 'Workbee: %s\n' "$1" >&2
    exit 1
}

# 1. Kiến trúc và hệ điều hành.
os="$(uname -s)"
arch="$(uname -m)"
[ "$os" = Linux ] && [ "$arch" = x86_64 ] \
    || fail "Workbee hiện chỉ hỗ trợ Linux x86_64 (máy này: $os $arch)."

# 2. glibc ≥ 2.35 (binary được dựng trên Ubuntu 22.04).
# WHY không dùng awk: ảnh tối giản (openSUSE Tumbleweed) không có awk.
glibc="$(getconf GNU_LIBC_VERSION 2>/dev/null || true)"
glibc="${glibc#glibc }"
[ -n "$glibc" ] || fail "Không xác định được phiên bản glibc; Workbee cần glibc 2.35 trở lên."
if [ "$(printf '%s\n2.35\n' "$glibc" | sort -V | head -1)" != 2.35 ]; then
    fail "Cần glibc 2.35 trở lên (máy này: $glibc)."
fi

# 3. Bản .deb và bản curl dùng chung đường dẫn tích hợp, không được cùng tồn tại.
if command -v dpkg-query >/dev/null 2>&1 \
    && dpkg-query -W -f='${Status}' workbee 2>/dev/null | grep -q 'install ok installed'; then
    fail "Máy đã cài Workbee bằng gói .deb. Hãy gỡ trước: sudo apt remove workbee"
fi

# 3b. Chỉ thay bản do lệnh cài này tạo (có marker); file trùng tên của ứng dụng khác thì dừng, không đụng vào.
marker="$PREFIX/lib/workbee/.workbee-install"
if [ -e "$PREFIX/lib/workbee" ] && [ ! -f "$marker" ]; then
    fail "$PREFIX/lib/workbee đã có nhưng không phải của Workbee; không ghi đè. Hãy dời thư mục này rồi chạy lại."
fi
if [ ! -f "$marker" ]; then
    for name in workbee workbee-gui; do
        [ ! -e "$PREFIX/bin/$name" ] \
            || fail "$PREFIX/bin/$name đã có nhưng không phải bản cài Workbee; không ghi đè. Hãy dời file này rồi chạy lại."
    done
fi

# 4. Gói hệ thống không đóng kèm được: hỏi rồi tự cài bằng sudo; không hỏi được thì chỉ in lệnh.
ids="$(. "$OS_RELEASE" 2>/dev/null; printf '%s %s' "${ID:-}" "${ID_LIKE:-}")"
# Tên gói đã kiểm trong container ngày 2026-11-27 (xem docs/superpowers/specs/2026-11-27-workbee-install-appindicator-design.md).
ext_pkg=""
ext_uuid=appindicatorsupport@rgcjonas.gmail.com
case " $ids " in
    *" fedora "*) pm="dnf install"; pm_run="dnf install -y"
        pkg_webkit=webkit2gtk4.1; pkg_tray=libayatana-appindicator-gtk3; pkg_nautilus=nautilus-python
        ext_pkg=gnome-shell-extension-appindicator ;;
    *" arch "*) pm="pacman -S"; pm_run="pacman -S --needed --noconfirm"
        pkg_webkit=webkit2gtk-4.1; pkg_tray=libayatana-appindicator; pkg_nautilus=nautilus-python
        ext_pkg=gnome-shell-extension-appindicator ;;
    # WHY python3-nautilus: openSUSE chỉ có python3XX-nautilus; zypper giải tên này theo capability. Không có gói AppIndicator.
    *" opensuse"*|*" suse "*) pm="zypper install"; pm_run="zypper --non-interactive install"
        pkg_webkit=libwebkit2gtk-4_1-0; pkg_tray=libayatana-appindicator3-1; pkg_nautilus=python3-nautilus ;;
    *" debian "*|*" ubuntu "*) pm="apt install"; pm_run="apt-get install -y"
        pkg_webkit=libwebkit2gtk-4.1-0; pkg_tray=libayatana-appindicator3-1; pkg_nautilus=python3-nautilus
        ext_pkg=gnome-shell-extension-appindicator
        # WHY cùng tên gói: trên Ubuntu gói này mang UUID riêng của Ubuntu (26.04 giải qua Provides).
        case " $ids " in *" ubuntu "*) ext_uuid=ubuntu-appindicators@ubuntu.com ;; esac ;;
    *) pm="" ;;
esac

# WHY thử cả /sbin: PATH của người dùng thường trên Debian/openSUSE không có sbin, nơi chứa ldconfig.
libs=""
for candidate in ldconfig /sbin/ldconfig /usr/sbin/ldconfig; do
    if found="$("$candidate" -p 2>/dev/null)"; then
        libs="$found"
        break
    fi
done
missing=""
pkgs=""
if [ -z "$libs" ]; then
    printf 'Workbee: không chạy được ldconfig để kiểm thư viện; nếu Workbee không mở, hãy cài webkit2gtk-4.1 và libayatana-appindicator3.\n' >&2
else
    for lib in libwebkit2gtk-4.1.so.0 libayatana-appindicator3.so.1; do
        printf '%s\n' "$libs" | grep -q "$lib" && continue
        missing="$missing $lib"
        case "$lib" in
            libwebkit*) pkgs="$pkgs ${pkg_webkit:-}" ;;
            *) pkgs="$pkgs ${pkg_tray:-}" ;;
        esac
    done
fi

# Binding Python của Nautilus: thiếu thì menu chuột phải rơi về cây Scripts. Cùng thư mục với NAUTILUS_EXTENSION_DIRS bên Rust.
need_nautilus=""
if command -v nautilus >/dev/null 2>&1; then
    need_nautilus=1
    for dir in ${WORKBEE_NAUTILUS_DIRS-/usr/lib64/nautilus/extensions-4 /usr/lib/nautilus/extensions-4 /usr/lib/x86_64-linux-gnu/nautilus/extensions-4 /usr/lib/nautilus/extensions-3.0}; do
        [ -f "$dir/libnautilus-python.so" ] && need_nautilus=""
    done
fi
[ -z "$need_nautilus" ] || [ -z "$pm" ] || pkgs="$pkgs $pkg_nautilus"

# Extension AppIndicator của GNOME: chưa bật thì không thấy icon khay. Chỉ kiểm trong phiên GNOME (không qua ssh).
ext_enable=""
need_ext=""
ext_manual=""
case "${XDG_CURRENT_DESKTOP:-}" in
    *GNOME*)
        # WHY bỏ qua khi `list` lỗi: Shell không trả lời (Flashback, Budgie, `su`) thì không biết gì đã cài.
        if command -v gnome-extensions >/dev/null 2>&1 \
            && all_ext="$(gnome-extensions list 2>/dev/null)" \
            && enabled_ext="$(gnome-extensions list --enabled 2>/dev/null)" \
            && ! printf '%s\n' "$enabled_ext" | grep -qE 'appindicatorsupport@rgcjonas.gmail.com|ubuntu-appindicators@ubuntu.com'; then
            ext_enable="$(printf '%s\n' "$all_ext" | grep -oE 'appindicatorsupport@rgcjonas.gmail.com|ubuntu-appindicators@ubuntu.com' | head -1 || true)"
            if [ -z "$ext_enable" ] && [ -n "$pm" ] && [ -n "$ext_pkg" ]; then
                need_ext=1
                pkgs="$pkgs $ext_pkg"
            elif [ -z "$ext_enable" ]; then
                ext_manual=1
            fi
        fi
        ;;
esac

# Bật extension cho người dùng hiện tại (không sudo).
enable_ext() {
    gnome-extensions enable "$1" 2>/dev/null && return 0
    # WHY gsettings: extension vừa cài chưa được GNOME Shell nạp tới lần đăng nhập sau, nên `enable` báo không tồn tại.
    command -v gsettings >/dev/null 2>&1 || return 1
    current="$(gsettings get org.gnome.shell enabled-extensions 2>/dev/null)" || return 1
    case "$current" in
        *"'$1'"*) return 0 ;;
        "@as []"|"[]") updated="['$1']" ;;
        *) updated="${current%]}, '$1']" ;;
    esac
    gsettings set org.gnome.shell enabled-extensions "$updated"
}
[ -z "$ext_enable" ] || enable_ext "$ext_enable" \
    || printf 'Workbee: chưa bật được AppIndicator; chạy: gnome-extensions enable %s\n' "$ext_enable" >&2

# Hỏi một lần rồi cài. WHY /dev/tty: với `curl … | sh`, stdin là phần còn lại của script.
# WHY </dev/null cho lệnh cài: lệnh con đọc stdin sẽ nuốt mất phần script chưa chạy.
# Chỉ hỏi khi thực sự cài được: có tty, và là root hoặc có sudo.
install_pkgs() {
    tty="${WORKBEE_TTY:-/dev/tty}"
    (: <"$tty") 2>/dev/null || return 1
    if [ "$(id -u 2>/dev/null)" = 0 ]; then
        runner=""
    elif command -v sudo >/dev/null 2>&1; then
        runner=sudo
    else
        return 1
    fi
    printf 'Cài luôn bằng sudo? [Y/n] '
    read -r answer <"$tty" || return 1
    case "$answer" in ""|y|Y|yes|Yes|c|C|có) ;; *) return 1 ;; esac
    $runner $pm_run $pkgs </dev/null
}

installed_nautilus=""
installed_ext=""
if [ -n "$missing$need_nautilus$need_ext" ]; then
    if [ -z "$pm" ]; then
        if [ -n "$missing" ]; then
            printf 'Workbee cần thư viện hệ thống còn thiếu:%s\n' "$missing"
            printf 'Hãy cài các thư viện trên bằng trình quản lý gói của bản Linux này rồi chạy lại.\n'
            exit 1
        fi
        printf 'Workbee: hãy cài gói nautilus-python của bản Linux này để có menu chuột phải theo file; tạm thời menu nằm trong mục Scripts.\n' >&2
    elif printf 'Workbee cần cài thêm:%s\n' "$pkgs" && install_pkgs; then
        [ -z "$need_nautilus" ] || installed_nautilus=1
        if [ -n "$need_ext" ]; then
            installed_ext=1
            enable_ext "$ext_uuid" \
                || printf 'Workbee: chưa bật được AppIndicator; sau khi đăng nhập lại hãy chạy: gnome-extensions enable %s\n' "$ext_uuid" >&2
        fi
    else
        printf 'Hãy cài bằng lệnh sau rồi chạy lại lệnh cài Workbee:\n  sudo %s%s\n' "$pm" "$pkgs"
        [ -z "$missing" ] || exit 1
        [ -z "$need_nautilus" ] || printf 'Tạm thời menu chuột phải của Workbee nằm trong mục Scripts.\n'
        [ -z "$need_ext" ] || printf 'Tạm thời icon Workbee chưa hiện trên khay; mở cửa sổ bằng lệnh: workbee tray\n'
    fi
fi

# 5. Tải và kiểm checksum trước khi đụng vào bản đang cài.
# WHY stage trong $PREFIX: cùng hệ tập tin nên các `mv` bên dưới là đổi tên nguyên tử; từ /tmp (tmpfs
# hoặc đĩa khác) `mv` thành copy và có thể để lại bản cài dở dang khi hết dung lượng.
mkdir -p "$PREFIX"
work="$(mktemp -d "$PREFIX/.workbee-stage.XXXXXX")"
trap 'rm -rf "$work"' EXIT
curl -fsSL -o "$work/$ASSET" "$BASE/$ASSET" || fail "Không tải được $BASE/$ASSET"
curl -fsSL -o "$work/$ASSET.sha256" "$BASE/$ASSET.sha256" || fail "Không tải được checksum"
(cd "$work" && sha256sum -c --status "$ASSET.sha256") \
    || fail "Checksum không khớp; bản tải về bị hỏng. Không thay đổi gì."
# WHY ×4: bản nén giải ra khoảng 3–4 lần, cộng thêm bản cũ sẽ được thay.
need_kb=$(( ($(wc -c < "$work/$ASSET") / 1024 + 1) * 4 ))
# WHY không awk: ảnh tối giản không có awk; dòng 2 của df là số liệu, cột 4 là dung lượng trống.
free_kb="$(df -Pk "$PREFIX" | sed -n 2p | tr -s ' ' | cut -d' ' -f4)"
[ "${free_kb:-0}" -ge "$need_kb" ] \
    || fail "Không đủ dung lượng trống trong $PREFIX (cần khoảng $((need_kb / 1024)) MB). Chưa thay đổi gì."
tar -xzf "$work/$ASSET" -C "$work"
new="$work/workbee"
version="$(cat "$new/VERSION")"

# 6. Tắt GUI đang chạy để không có GUI cũ nói chuyện với CLI mới.
gui_was_running=""
if pgrep -x workbee-gui >/dev/null 2>&1; then
    gui_was_running=1
    pkill -x workbee-gui || true
    i=0
    while pgrep -x workbee-gui >/dev/null 2>&1 && [ "$i" -lt 50 ]; do
        sleep 0.1
        i=$((i + 1))
    done
fi

# 7. Thay bản cũ. ponytail: mỗi bước là một rename nên cửa sổ hỏng rất nhỏ; làm giao dịch đầy đủ nếu có báo lỗi thực tế.
mkdir -p "$PREFIX/bin" "$PREFIX/lib" "$PREFIX/share/icons/hicolor/128x128/apps" "$PREFIX/share/doc"
printf '%s\n' "$version" > "$new/lib/workbee/.workbee-install"
rm -rf "$PREFIX/lib/workbee.new" "$PREFIX/lib/workbee.old" "$PREFIX/share/doc/workbee.new"
mv "$new/lib/workbee" "$PREFIX/lib/workbee.new"
mv "$new/share/doc/workbee" "$PREFIX/share/doc/workbee.new"
mv -f "$new/bin/workbee-gui" "$PREFIX/bin/workbee-gui"
mv -f "$new/bin/workbee" "$PREFIX/bin/workbee"
[ ! -e "$PREFIX/lib/workbee" ] || mv "$PREFIX/lib/workbee" "$PREFIX/lib/workbee.old"
mv "$PREFIX/lib/workbee.new" "$PREFIX/lib/workbee"
rm -rf "$PREFIX/lib/workbee.old" "$PREFIX/share/doc/workbee"
mv "$PREFIX/share/doc/workbee.new" "$PREFIX/share/doc/workbee"
mv -f "$new/share/icons/hicolor/128x128/apps/workbee.png" "$PREFIX/share/icons/hicolor/128x128/apps/workbee.png"

# 8. Menu chuột phải, launcher, autostart, Alt+C (tuỳ máy); in nguyên kết quả, kể cả mục không áp dụng.
if [ -z "${WORKBEE_SKIP_INTEGRATION:-}" ]; then
    "$PREFIX/bin/workbee" install-integration \
        || printf 'Workbee: một số mục tích hợp chưa cài được (xem ở trên); chạy lại: workbee install-integration\n' >&2
fi

# 9. Bật lại GUI nếu trước đó đang chạy.
if [ -n "$gui_was_running" ]; then
    nohup "$PREFIX/bin/workbee-gui" >/dev/null 2>&1 &
fi

# 10. Gợi ý PATH.
case ":$PATH:" in
    *":$PREFIX/bin:"*) ;;
    *) printf 'Thêm %s vào PATH để gõ được lệnh workbee:\n  echo '"'"'export PATH="$HOME/.local/bin:$PATH"'"'"' >> ~/.profile\n' "$PREFIX/bin" ;;
esac
printf 'Đã cài Workbee %s. Gỡ: workbee uninstall\n' "$version"
[ -z "$installed_nautilus" ] || printf 'Đóng hết cửa sổ Files rồi mở lại để thấy menu Workbee.\n'
[ -z "$installed_ext" ] || printf 'Đăng xuất rồi đăng nhập lại để thấy icon Workbee trên khay.\n'
[ -z "$ext_manual" ] || printf 'Để thấy icon Workbee trên khay, cài extension AppIndicator: https://extensions.gnome.org/extension/615/appindicator-support/\n'
