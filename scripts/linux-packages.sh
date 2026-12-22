#!/bin/bash
# Installs what a build needs on Ubuntu 22.04 or newer and on Debian 12 or newer.
set -euo pipefail
sudo apt-get update
sudo apt-get install -y --no-install-recommends build-essential curl file patchelf xdg-utils \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libssl-dev \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav
