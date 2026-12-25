#!/bin/sh
# Tries the application of a .dmg in its real window; the report and a picture go to trial/.
set -eu
mkdir -p trial mnt
hdiutil attach "$1" -mountpoint mnt -nobrowse -quiet
rm -rf PopTune.app
cp -R mnt/PopTune.app .
hdiutil detach mnt -quiet
codesign --verify --deep --strict --verbose=2 PopTune.app
lipo -archs PopTune.app/Contents/MacOS/*
POPTUNE_SELFTEST=$PWD/trial ./PopTune.app/Contents/MacOS/poptune-app &
i=0
while [ ! -f trial/result.txt ] && [ $i -lt 180 ]; do sleep 1; i=$((i + 1)); done
sleep 2
screencapture -x trial/window.png || true
cat trial/result.txt
echo "::notice::$(awk '{printf "%s%%0A", $0}' trial/result.txt)"
sips -Z 1000 -s format jpeg -s formatOptions 40 trial/window.png --out trial/small.jpg > /dev/null && echo "::notice title=picture::$(base64 -i trial/small.jpg | tr -d '\n')"
wait $!
