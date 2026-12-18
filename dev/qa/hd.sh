# Chụp Workbee 2× (2560x1640) cho video giới thiệu. Dùng: . ~/qa/hd.sh ; toạ độ = toạ độ 1280 × 2
export DISPLAY=:78 GDK_BACKEND=x11 GDK_SCALE=2
unset WAYLAND_DISPLAY
snap(){ ffmpeg -loglevel error -y -f x11grab -video_size 2560x1640 -i :78+0,0 -frames:v 1 ~/qa/hd/$1.png; }
clk(){ xdotool mousemove $(($1*2)) $(($2*2)) click 1; sleep ${3:-0.6}; }
down(){ xdotool mousemove $((${2:-1000}*2)) 1200; for i in $(seq 1 $1); do xdotool click 5; sleep 0.08; done; sleep 0.6; }
up(){ xdotool mousemove $((${2:-1000}*2)) 1200; for i in $(seq 1 $1); do xdotool click 4; sleep 0.08; done; sleep 0.6; }
clip(){ setsid xclip -selection clipboard </dev/stdin >/dev/null 2>&1; }
pick(){ w=$(xdotool search --onlyvisible --name "Open File" | head -1); [ -z "$w" ] && { echo "no dialog"; return; }; xdotool windowfocus --sync $w; xdotool key --window $w ctrl+l; sleep 0.4; xdotool type --window $w --delay 20 "$1"; sleep 0.5; xdotool key --window $w Return; sleep 1.5; }
go(){ clk 600 32; xdotool type --delay 30 "$1"; sleep 0.8; xdotool key Return; sleep 1.5; }
start(){ pkill -x workbee-gui; sleep 0.5; pgrep -a -x Xvfb | grep -q " :78" || { Xvfb :78 -screen 0 2600x1700x24 >/dev/null 2>&1 & sleep 2; }
  (WORKBEE_PDFIUM_DIR=$HOME/workbee/third_party/pdfium/lib WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 dbus-run-session -- $HOME/workbee/target/debug/workbee-gui --show-khay >/tmp/qa-hd.log 2>&1 &); sleep 10
  W=$(xdotool search --name "Tiện ích văn phòng" | head -1); xdotool windowmove $W 0 0 windowsize $W 2560 1640; sleep 1; }
