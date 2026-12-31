#!/usr/bin/env bash
# Takes every picture and video of the program again: README, the list of models, promo sheets, social preview.
# Run it in Git Bash after any change in the interface, then open what it made. It needs ffmpeg and Edge.
#   docs/shoot.sh            everything in the repository
#   docs/shoot.sh video      also the large video and the Chinese pictures for posts, in dist/promotion
set -euo pipefail
cd "$(dirname "$0")/.."
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT

cargo build --release --examples
examples=${CARGO_TARGET_DIR:-target}/x86_64-pc-windows-gnullvm/release/examples

# The film tells the size of its frame first, and ffmpeg has to know it before the frames.
# film <scale> <round|square> <language> <file> <options of ffmpeg>
film() {
    local size="$temp/$3-$1" file=$4
    "$examples/film.exe" "$1" "$2" "$3" 2>"$size" | {
        until grep -q x "$size"; do sleep 0.1; done
        # Into another file first: a failed shooting must not spoil the old video.
        ffmpeg -v error -y -f rawvideo -pix_fmt bgra -s "$(head -1 "$size" | tr -d '\r\n')" -r 60 -i - "${@:5}" "$temp/$3-$(basename "$file")"
    }
    mv "$temp/$3-$(basename "$file")" "$file"
}

"$examples/pictures.exe"
"$examples/looks.exe"
jobs=()
for lang in en ru uk; do
    film 2 round $lang docs/images/$lang/film.webp -vf "fps=30,format=yuva420p" -c:v libwebp_anim -q:v 80 -loop 0 &
    jobs+=($!)
done
powershell -NoProfile -ExecutionPolicy Bypass -File promo/render.ps1 &
jobs+=($!)
for job in "${jobs[@]}"; do wait "$job"; done

if [ "${1:-}" = video ]; then
    mkdir -p dist/promotion/video
    film 4 square en dist/promotion/video/budsbar.mp4 -vf "scale=out_color_matrix=bt709:out_range=tv" -c:v libx264 \
        -tune animation -crf 14 -pix_fmt yuv420p -colorspace bt709 -color_primaries bt709 -color_trc bt709 -movflags +faststart
    cp docs/images/en/film.webp dist/promotion/video/budsbar.webp
    "$examples/pictures.exe" zh-CN "$temp"
    for name in hero states windows; do mv "$temp/$name-light.png" "dist/promotion/zh-$name.png"; done
fi
git status --short docs promo
