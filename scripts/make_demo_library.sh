#!/usr/bin/env bash
# Generates a demo music library with real MP3/FLAC files, ID3/Vorbis tags and
# embedded cover art. Used for manual testing and UI screenshots.
#
# Usage: scripts/make_demo_library.sh <output-dir>
set -euo pipefail
out="${1:-/tmp/nava-demo}"
mkdir -p "$out"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

no_text=""
if ! ffmpeg -hide_banner -filters 2>/dev/null | grep -q " drawtext "; then
  echo "ffmpeg without drawtext; covers will have no text" >&2
  no_text=1
fi

# artist|album|year|genre|colour0|colour1|codec|tracks(title;duration_seconds ...)
albums=(
  "Lumen Waves|Night Drive|2021|Synthwave|#1b2a49|#ff6b6b|mp3|Neon Rain:214;Midnight Signal:187;Afterglow:243;Static Hearts:201"
  "Lumen Waves|Horizon Line|2024|Synthwave|#0f2027|#2c5364|mp3|First Light:198;Horizon Line:221;Slow Orbit:256;Window Seat:183"
  "Sahar & The Dunes|Shabgard|2019|Persian Folk|#5a1a1a|#f6b26b|flac|شبگرد:212;کویر:198;آواز باران:244;صحرا:176"
  "Sahar & The Dunes|Del-e Man|2023|Persian Pop|#3c1053|#f5af19|mp3|دل من:204;ستاره:189;پرواز:233"
  "Iron Meridian|Forged|2016|Metal|#141e30|#4b1248|mp3|Hammerfall:221;Ash and Iron:245;The Anvil:198;Stormbringer:267;Ember:203"
  "Iron Meridian|Vehicles of Light|2020|Metal|#23074d|#cc5333|flac|Solar Flare:234;Vehicles of Light:267;Rust:201"
  "Nora Bell|Paper Boats|2018|Indie|#a1c4fd|#c2e9fb|mp3|Paper Boats:176;Harbour:191;Small Hours:158;Driftwood:203;Lanterns:169"
  "Nora Bell|Field Notes|2022|Indie|#fbc2eb|#a6c1ee|flac|Field Notes:181;Meadowlark:194;Northern Line:172"
  "The Cobalt Quartet|Blue Hour|2015|Jazz|#0f0c29|#302b63|mp3|Blue Hour:257;Sidewalk:198;Velvet Step:233;Last Call:187"
  "Kaveh|Ravesht|2017|Classical|#3a1c71|#d76d77|mp3|پیش‌درآمد:201;راورشه:266;ساز و باوه:188"
  "Dust & Echo|Low Frequencies|2012|Electronic|#1a2a6c|#b21f1f|mp3|Sub Bass:222;Tape Hiss:196;Low Frequencies:240"
  "Dust & Echo|Terrain|2025|Electronic|#42275a|#734b6d|flac|Terrain:205;Ridge:234;Scree:177;Valley Floor:249"
  "Various Artists|Mixtape Vol. 1|2020|Rock|#2b5876|#4e4376|mp3|Track One:199;Track Two:211;Track Three:186"
)

make_cover() {
  local file="$1" c0="$2" c1="$3" title="$4"
  if [ -n "${no_text:-}" ]; then
    ffmpeg -loglevel error -y -f lavfi -i "gradients=s=600x600:c0=${c0}:c1=${c1}:x0=0:y0=0:x1=600:y1=600" -frames:v 1 "$file"
  else
    ffmpeg -loglevel error -y -f lavfi -i "gradients=s=600x600:c0=${c0}:c1=${c1}:x0=0:y0=0:x1=600:y1=600" \
      -vf "drawbox=x=40:y=40:w=520:h=520:color=black@0.25:t=fill,drawtext=text='${title}':fontcolor=white:fontsize=44:x=(w-text_w)/2:y=(h-text_h)/2" \
      -frames:v 1 "$file"
  fi
}

index=0
for spec in "${albums[@]}"; do
  IFS='|' read -r artist album year genre c0 c1 codec tracks <<<"$spec"
  dir="$out/$artist/$album"
  mkdir -p "$dir"
  cover="$tmp/cover_$index.png"
  make_cover "$cover" "$c0" "$c1" "$album"
  track_no=1
  IFS=';' read -ra pairs <<<"$tracks"
  while [ "$track_no" -le "${#pairs[@]}" ]; do
    title="${pairs[$((track_no - 1))]%:*}"
    secs="${pairs[$((track_no - 1))]##*:}"
    freq=$((180 + index * 23 + track_no * 41))
    audio_args=(-f lavfi -i "aevalsrc=0.22*sin(2*PI*${freq}*t)+0.14*sin(2*PI*${freq}*1.25*t)+0.09*sin(2*PI*${freq}*1.5*t):s=44100:d=${secs}")
    meta=(-metadata "title=$title" -metadata "artist=$artist" -metadata "album=$album" -metadata "album_artist=$artist" \
      -metadata "genre=$genre" -metadata "date=${year}-01-01" -metadata "track=${track_no}/${#pairs[@]}" -metadata "disc=1")
    name=$(printf "%02d - %s.%s" "$track_no" "$title" "$codec")
    if [ "$codec" = "mp3" ]; then
      ffmpeg -loglevel error -y "${audio_args[@]}" -i "$cover" -map 0:a -map 1:v "${meta[@]}" -c:a libmp3lame -b:a 128k -c:v copy -disposition:v attached_pic -id3v2_version 3 "$dir/$name"
    else
      ffmpeg -loglevel error -y "${audio_args[@]}" -i "$cover" -map 0:a -map 1:v "${meta[@]}" -c:a flac -c:v copy -disposition:v attached_pic "$dir/$name"
    fi
    track_no=$((track_no + 1))
  done
  index=$((index + 1))
done

# One untagged file and one file without a cover, to exercise fallbacks.
mkdir -p "$out/Unknown"
ffmpeg -loglevel error -y -f lavfi -i "sine=frequency=330:duration=95" -c:a libmp3lame -b:a 128k "$out/Unknown/untitled rehearsal.mp3"
ffmpeg -loglevel error -y -f lavfi -i "sine=frequency=392:duration=142" -metadata title="No Cover" -metadata artist="Ghost Track" -metadata album="Singles" -c:a libmp3lame -b:a 128k "$out/Unknown/no cover.mp3"

echo "Demo library written to $out"
find "$out" -type f \( -name "*.mp3" -o -name "*.flac" \) | wc -l
