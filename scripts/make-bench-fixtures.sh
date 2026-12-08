#!/usr/bin/env bash
# Regenerates the tiny smoke dataset in tests/fixtures/audio with the macOS Indonesian voice (Damayanti).
# Synthetic speech: it proves the harness works end to end. It is NOT a measure of real accuracy.
# For real numbers, point okbench at recordings you own: <subset>/<name>.wav (16 kHz mono 16-bit) + <name>.txt
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=tests/fixtures/audio
mkdir -p "$OUT/clean-id" "$OUT/mixed-id-en"
say_clip() { # dir name text
  say -v Damayanti -o "$OUT/$1/$2.wav" --file-format=WAVE --data-format=LEI16@16000 "$3"
  printf '%s\n' "$3" > "$OUT/$1/$2.txt"
}
say_clip clean-id 01 "Selamat pagi semuanya, hari ini kita akan membahas rencana kerja minggu depan."
say_clip clean-id 02 "Tolong kirimkan laporan keuangan sebelum jam lima sore."
say_clip clean-id 03 "Saya sedang dalam perjalanan menuju kantor dan akan tiba sebentar lagi."
say_clip mixed-id-en 01 "Tolong deploy ke production sekarang."
say_clip mixed-id-en 02 "Kita perlu review pull request itu sebelum merge ke main."
say_clip mixed-id-en 03 "Server staging down, cek log di dashboard monitoring."
