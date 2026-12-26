#!/bin/bash
# Opens the real program on a pretend Wayland screen with a red wallpaper, and checks that the window is painted
# in full and stays so. WebKitGTK 2.54 once left out everything but what had just changed. Needs sway, swaybg, grim, wtype and python-pillow.
set -uo pipefail
B=${1:-cli-desktop}
W=$(mktemp -d); export XDG_RUNTIME_DIR=$W/run CLI_DESKTOP_DIR=$W/data
mkdir -m700 "$W/run"
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 LIBGL_ALWAYS_SOFTWARE=1
unset DISPLAY
printf 'output * bg #ff0000 solid_color\noutput HEADLESS-1 resolution 1280x800\nfor_window [app_id=".*"] floating enable, border none\n' > "$W/conf"
# A copy has no file capabilities, which containers refuse.
cp "$(command -v sway)" "$W/sway"
"$W/sway" -c "$W/conf" > "$W/sway.log" 2>&1 & SWAY=$!
for _ in $(seq 50); do S=$(ls "$W/run" | grep -m1 '^wayland-[0-9]*$') && break; sleep .1; done
[ -n "$S" ] || { cat "$W/sway.log"; exit 2; }
export WAYLAND_DISPLAY=$S
"$B" > "$W/app.log" 2>&1 & APP=$!
sleep 6
bad=0
for n in 1 2 3; do
    timeout 5 "$B" "$([ $n = 2 ] && echo quick)" > /dev/null 2>&1
    [ $n = 3 ] && wtype -s 120 'task typed here' && wtype -k Return
    sleep 1.3
    grim "$W/$n.png"
    python3 - "$W/$n.png" "$n" <<'P' || bad=1
import sys, io, base64
from PIL import Image
i = Image.open(sys.argv[1]).convert('RGB')
o = io.BytesIO(); i.resize((960, 600)).save(o, 'JPEG', quality=60)
print('PICTURE', sys.argv[2], base64.b64encode(o.getvalue()).decode())
# The window is 1100x720 in the middle. Red inside it is wallpaper showing through, and every corner has something in it.
w, h = i.size
c = i.crop(((w - 1000) // 2, (h - 700) // 2, (w + 1000) // 2, (h + 700) // 2))
def count(box, f):
    return sum(f(c.getpixel((x, y))) for y in range(box[1], box[3]) for x in range(box[0], box[2], 2))
red = count((0, 0, 1000, 700), lambda p: p[0] > 150 and p[1] < 60)
green = [count(b, lambda p: p[1] > 80 and p[0] < 60) for b in ((0, 0, 400, 60), (600, 0, 1000, 60), (0, 600, 400, 700), (600, 600, 1000, 700))]
print(f'picture {sys.argv[2]}: {red} red, green in the corners {green}')
sys.exit(red > 100 or min(green) < 20)
P
done
tail -5 "$W/app.log"
kill $APP $SWAY
exit $bad
