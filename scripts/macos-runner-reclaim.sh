#!/usr/bin/env bash
# Best-effort disk-space reclaim + runner facts for the macOS CI legs (#192).
#
# The macos-latest leg has died around the 16-minute mark with no uploaded logs
# (BlobNotFound) while every other lane stayed green on the same commits. With
# no logs the cause cannot be pinned down, so this script helps whichever
# pressure is responsible: it frees space from image junk this project never
# uses, and it prints sw_vers/df facts so the next occurrence leaves evidence
# behind even when the runner dies before uploading step logs.
#
# Every destructive operation is guarded — a missing path or tool is a no-op,
# never a job failure. Intended for macOS runners only; callers gate on it.
set -u

echo "=== macOS runner facts (before reclaim) ==="
sw_vers 2>/dev/null || true
xcodebuild -version 2>/dev/null || true
df -h / /System/Volumes/Data 2>/dev/null || df -h || true

# Simulator caches and Xcode derived data: cargo builds never touch these.
rm -rf "$HOME/Library/Developer/CoreSimulator/Caches" \
       "$HOME/Library/Developer/CoreSimulator/Devices" \
       "$HOME/Library/Developer/Xcode/DerivedData" 2>/dev/null || true
xcrun simctl delete unavailable >/dev/null 2>&1 || true

# Preinstalled applications no ValkyrieSSH job uses. Guarded: absent names skip.
for app in /Applications/Emerald.app \
           /Applications/Slicer.app \
           "/Applications/Google Chrome.app" \
           "/Applications/Mozilla Firefox.app"; do
  if [ -e "$app" ]; then sudo rm -rf "$app" 2>/dev/null || true; fi
done

echo "=== macOS runner facts (after reclaim) ==="
df -h / /System/Volumes/Data 2>/dev/null || df -h || true
