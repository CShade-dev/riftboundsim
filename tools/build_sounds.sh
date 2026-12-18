#!/bin/bash
# Builds crates/desktop/assets/sounds/ from Kenney's CC0 audio packs (kenney.nl: Casino Audio,
# Impact Sounds, Interface Sounds, RPG Audio, Music Jingles). Each game sound is one or more
# variants; a variant is a single file or two layered with ffmpeg. Output: mono 44.1 kHz Ogg,
# peak -1 dB, trailing silence trimmed.
#
#   tools/build_sounds.sh <folder with the pack .ogg files>
set -euo pipefail
SRC=${1:?folder with the Kenney .ogg files}
OUT=$(cd "$(dirname "$0")/.." && pwd)/crates/desktop/assets/sounds
mkdir -p "$OUT"; rm -f "$OUT"/*.ogg

# one: NAME SRC [GAIN_DB]   layer: NAME A B B_GAIN_DB B_DELAY_MS
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
TAIL="silenceremove=stop_periods=-1:stop_duration=0.08:stop_threshold=-55dB,areverse,afade=t=in:d=0.01,areverse"
# peak-normalize to -1 dB (plus GAIN_DB) and encode
finish() {
  local peak; peak=$(ffmpeg -hide_banner -i "$TMP/$1.wav" -af volumedetect -f null - 2>&1 | sed -n 's/.*max_volume: \(-*[0-9.]*\) dB/\1/p')
  ffmpeg -v error -y -i "$TMP/$1.wav" -af "volume=$(python3 -c "print(-1 - ($peak) + ${2:-0})")dB" -ar 44100 -c:a libvorbis -q:a 4 "$OUT/$1.ogg"
}
one() {
  ffmpeg -v error -y -i "$SRC/$2" -af "aformat=channel_layouts=mono,$TAIL" -ar 44100 "$TMP/$1.wav"
  finish "$1" "${3:-0}"
}
layer() {
  ffmpeg -v error -y -i "$SRC/$2" -i "$SRC/$3" -filter_complex "[0]aformat=channel_layouts=mono[a];[1]aformat=channel_layouts=mono,volume=${4}dB,adelay=${5}[b];[a][b]amix=inputs=2:duration=longest:normalize=0,$TAIL" -ar 44100 "$TMP/$1.wav"
  finish "$1" 0
}

one click_1 click_001.ogg
for i in 1 2 3 4; do one draw_$i card-slide-$i.ogg; done
for i in 1 2 3 4; do layer play_unit_$i card-place-$i.ogg impactSoft_medium_00$((i-1)).ogg -12 0; done
for i in 1 2 3 4; do layer play_spell_$i card-shove-$i.ogg glass_004.ogg -14 60; done
for i in 1 2; do layer play_gear_$i card-place-$i.ogg metalLatch.ogg -10 40; done
for i in 1 2 3; do layer hide_$i cloth$i.ogg card-slide-$((i+4)).ogg -6 0; done
for i in 5 6 7 8; do one move_$((i-4)) card-slide-$i.ogg; done
for i in 0 1 2 3 4; do one hit_$((i+1)) impactPunch_medium_00$i.ogg; done
for i in 0 1 2 3; do layer die_$((i+1)) impactSoft_heavy_00$i.ogg card-shove-$((i+1)).ogg -8 120; done
for i in 1 2 3; do one combat_$i drawKnife$i.ogg; done
for i in 1 2 3 4 5 6; do one score_$i chips-stack-$i.ogg; done
layer conquer_1 impactBell_heavy_002.ogg chips-stack-3.ogg -6 0
one your_turn_1 jingles-hit_11.ogg
one their_turn_1 jingles-hit_06.ogg -8
one win_1 jingles-hit_14.ogg
one lose_1 jingles-hit_08.ogg
one error_1 error_004.ogg
for i in 1 2 3; do one rune_$i chip-lay-$i.ogg; done
for i in 1 2; do one pack_tear_$i cards-pack-open-$i.ogg; done
one card_flip_1 card-fan-1.ogg
one reveal_rare_1 glass_004.ogg
layer reveal_epic_1 jingles-hit_02.ogg glass_004.ogg -6 200
layer reveal_foil_1 glass_001.ogg glass_005.ogg -3 110
ffmpeg -v error -y -i "$SRC/card-shuffle.ogg" -af "aformat=channel_layouts=mono,atrim=0:1.7,afade=t=out:st=1.3:d=0.4" -ar 44100 "$TMP/shuffle_1.wav"; finish shuffle_1 0
ls "$OUT" | wc -l; du -sh "$OUT"
