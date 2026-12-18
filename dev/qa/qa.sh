# QA Workbee trên màn hình ảo :77 của máy 169. Dùng: . ~/qa/qa.sh
export DISPLAY=:77 GDK_BACKEND=x11
unset WAYLAND_DISPLAY
snap(){ ffmpeg -loglevel error -y -f x11grab -video_size 1280x820 -i :77+0,0 -frames:v 1 ~/qa/shots/$1.png; }
clk(){ xdotool mousemove $1 $2 click 1; sleep ${3:-0.6}; }
start(){ pkill -x workbee-gui; sleep 0.5; pgrep -x Xvfb >/dev/null || { Xvfb :77 -screen 0 1600x1100x24 >/dev/null 2>&1 & sleep 2; }
  (WORKBEE_PDFIUM_DIR=$HOME/workbee/third_party/pdfium/lib WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 dbus-run-session -- $HOME/workbee/target/debug/workbee-gui --show-khay >/tmp/qa-gui.log 2>&1 &); sleep 9
  W=$(xdotool search --name "Tiện ích văn phòng" | head -1); xdotool windowmove $W 0 0 windowsize $W 1280 820; sleep 0.8; }
pickfile(){ clk $1 $2 1.8; printf "%s" "$3" | setsid xclip -selection clipboard >/dev/null 2>&1; xdotool key ctrl+l; sleep 0.3; xdotool key ctrl+a ctrl+v; sleep 0.4; xdotool key Return; sleep 1.5; }
clip(){ setsid xclip -selection clipboard </dev/stdin >/dev/null 2>&1; }
