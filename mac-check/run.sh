#!/bin/bash
# One dictation with the finished app: BlackHole plays the clip into the microphone, TextEdit gets the text.
set -uo pipefail
out=/tmp/check; mkdir -p $out; cd "$(dirname "$0")"
data="$HOME/Library/Application Support/app.riplet.desktop"
mkdir -p "$data/models" "$data/runtimes/speech" "$data/runtimes/text"
get() { curl -sSfL --retry 3 "$@"; }
get -o "$data/models/nemotron-3.5-asr-streaming-0.6b.q8_0.gguf" https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b/resolve/main/nemotron-3.5-asr-streaming-0.6b.q8_0.gguf & a=$!
get -o "$data/models/Qwen3.5-0.8B-Q4_K_M.gguf" https://huggingface.co/unsloth/Qwen3.5-0.8B-GGUF/resolve/main/Qwen3.5-0.8B-Q4_K_M.gguf & b=$!
(get https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-macos-aarch64-cpu.tar.gz | tar -xz --strip-components 1 -C "$data/runtimes/speech"
 get https://github.com/ggml-org/llama.cpp/releases/download/b13550/llama-b13550-bin-macos-arm64.tar.gz | tar -xz --strip-components 1 -C "$data/runtimes/text") & c=$!
(HOMEBREW_NO_AUTO_UPDATE=1 brew install -q blackhole-2ch switchaudio-osx > $out/brew.txt 2>&1) & d=$!
swiftc -O keys.swift -o /tmp/keys & e=$!
mkdir -p /tmp/app; gh api "repos/$GH_REPO/actions/artifacts/$(cat artifact.txt)/zip" > /tmp/app.zip; unzip -oq /tmp/app.zip -d /tmp/app
tar -xzf "$(find /tmp/app -name '*.app.tar.gz')" -C /Applications
wait $a $b $c $d $e
cat > "$data/runtimes/runtimes.json" <<J
{"speech":"$data/runtimes/speech/bin/nemo-speech","text":"$data/runtimes/text/llama-server","backend":"cpu"}
J
ls -la "$data/models" "$data/runtimes"; tail -5 $out/brew.txt
csrutil status
grant() { sudo sqlite3 "$1" "INSERT OR REPLACE INTO access (service,client,client_type,auth_value,auth_reason,auth_version,indirect_object_identifier_type,indirect_object_identifier,flags) VALUES ('$2','app.riplet.desktop',0,2,4,1,0,'UNUSED',0)" && echo "granted $2"; }
grant "/Library/Application Support/com.apple.TCC/TCC.db" kTCCServiceAccessibility
grant "$HOME/Library/Application Support/com.apple.TCC/TCC.db" kTCCServiceMicrophone
sudo killall tccd coreaudiod; sleep 3
SwitchAudioSource -a; SwitchAudioSource -t output -s "BlackHole 2ch"; SwitchAudioSource -t input -s "BlackHole 2ch"
osascript -e 'set volume output volume 100' -e 'set volume input volume 100'
say -v Samantha -o /tmp/one.aiff "Remember to call Maya tomorrow, and bring the blue folder to the meeting."
say -v Samantha -o /tmp/two.aiff "The second sentence comes from a click on the pill."

front() { lsappinfo info -only name "$(lsappinfo front)"; }
shot() { screencapture -x "$out/$1.png"; }
open -g --stderr $out/riplet.err --stdout $out/riplet.out /Applications/Riplet.app
sleep 8
printf '' > /tmp/note.txt; open -a TextEdit /tmp/note.txt; sleep 4
front; shot 1-before
/tmp/keys hold; sleep 1.5; shot 2-holding; afplay /tmp/one.aiff; sleep .6; shot 3-spoken; /tmp/keys release
for i in $(seq 40); do sleep 1.5; /tmp/keys cmd 1; [ -s /tmp/note.txt ] && break; done
echo "after $i checks:"; cat /tmp/note.txt; echo; front; shot 4-typed

# The resting pill is in the middle of the lower edge, above the Dock.
place=$(swift -e 'import AppKit; let s = NSScreen.screens[0]; print(Int(s.frame.midX), Int(s.frame.height - s.visibleFrame.minY) - 20)')
echo "pill at $place"
/tmp/keys click $place; sleep 1.5; front; shot 5-pill-clicked; afplay /tmp/two.aiff; sleep .6
/tmp/keys hold; /tmp/keys release
before=$(wc -c < /tmp/note.txt)
for i in $(seq 30); do sleep 1.5; /tmp/keys cmd 1; [ "$(wc -c < /tmp/note.txt)" -gt "$before" ] && break; done
cat /tmp/note.txt; echo; front; shot 6-end
sqlite3 -header "$data/riplet.sqlite" 'select id,status,raw_transcript,final_text from history'
echo "--- errors"; cat $out/riplet.err | tail -40
cp /tmp/note.txt $out/
grep -qi 'maya' /tmp/note.txt
