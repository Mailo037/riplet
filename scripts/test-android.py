"""Uses the real app in an Android emulator like a person: introduction, download, keyboard, one
dictation. Leaves pictures, a video and the texts in a folder.

Usage: python3 scripts/test-android.py <app.apk> <speech.wav> <output folder>
The sound goes straight into the microphone of the emulator, see .github/workflows/android.yml.
With PROBE=1 only the microphone is tested.
"""
import os
import re
import subprocess
import sys
import threading
import time
import wave
from pathlib import Path

import grpc

import emulator_controller_pb2 as emulator
import emulator_controller_pb2_grpc as control

APK, SPEECH, OUT = sys.argv[1], sys.argv[2], Path(sys.argv[3])
APP = "app.riplet.android"
OUT.mkdir(parents=True, exist_ok=True)
recording = True


def adb(*args, check=True, binary=False):
    result = subprocess.run(["adb", *args], capture_output=True, timeout=300)
    if check and result.returncode:
        raise RuntimeError(f"adb {' '.join(args)}: {result.stderr.decode()}")
    return result.stdout if binary else result.stdout.decode(errors="replace")


def film():
    # Android stops a recording after three minutes.
    part = 0
    while recording:
        adb("shell", "screenrecord", "--bit-rate", "8000000", f"/sdcard/part{part:02}.mp4", check=False)
        part += 1


def picture(name):
    (OUT / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p", binary=True))


def nodes():
    adb("shell", "uiautomator", "dump", "/sdcard/ui.xml", check=False)
    page = adb("shell", "cat", "/sdcard/ui.xml", check=False)
    for node in re.findall(r"<node [^>]*>", page):
        value = lambda key: re.search(rf' {key}="([^"]*)"', node).group(1)
        box = [int(number) for number in re.findall(r"\d+", value("bounds"))]
        yield (value("text") or value("content-desc")).strip(), box


def wait_for(*wanted, seconds=60):
    end = time.time() + seconds
    while time.time() < end:
        for text, box in nodes():
            if any(re.fullmatch(want, text) for want in wanted):
                return text, box
        time.sleep(1)
    picture("missing")
    raise RuntimeError(f"Not on the screen: {wanted}. There is: {[text for text, _ in nodes() if text]}")


def tap(*wanted, seconds=60):
    text, (left, top, right, bottom) = wait_for(*wanted, seconds=seconds)
    adb("shell", "input", "tap", str((left + right) // 2), str((top + bottom) // 2))
    time.sleep(1.5)
    return text


class Voice(threading.Thread):
    """One sound for the whole test: silence, and the sentence when asked. The microphone of the
    emulator does not survive a sound that ends in the middle."""

    def __init__(self):
        super().__init__(daemon=True)
        self.asked, self.said = threading.Event(), threading.Event()

    def packets(self):
        with wave.open(SPEECH) as sound:
            rate, sentence = sound.getframerate(), sound.readframes(sound.getnframes())
        kind = emulator.AudioFormat(samplingRate=rate, format=emulator.AudioFormat.AUD_FMT_S16)
        size = rate // 50 * 2
        while True:
            if self.asked.is_set():
                self.asked.clear()
                for start in range(0, len(sentence), size):
                    if self.asked.is_set():
                        # The rest of a sentence that nobody listened to.
                        break
                    yield emulator.AudioPacket(format=kind, audio=sentence[start:start + size])
                else:
                    self.said.set()
                continue
            yield emulator.AudioPacket(format=kind, audio=bytes(size))

    def run(self):
        with grpc.insecure_channel("localhost:8554") as channel:
            control.EmulatorControllerStub(channel).injectAudio(self.packets())

    def speak(self):
        self.said.clear()
        self.asked.set()


voice = Voice()


def speak():
    voice.speak()
    if not voice.said.wait(30):
        raise RuntimeError("Nobody listened to the microphone")
    time.sleep(0.5)


def program():
    return adb("shell", "pidof", APP, check=False).strip()


def stays(before, what):
    if not before or program() != before:
        raise RuntimeError(f"Riplet ended: {what}")
    print("Riplet goes on:", what)


def close_and_reopen(name, away=0):
    before = program()
    tasks = re.findall(rf"Task\{{\w+ #(\d+)[^}}\n]*{re.escape(APP)}", adb("shell", "dumpsys", "activity", "activities"))
    if not tasks:
        raise RuntimeError("The window of Riplet is not in the list")
    adb("shell", "am", "stack", "remove", tasks[0])
    for _ in range(20):
        time.sleep(1)
        if f"{APP}/.MainActivity" not in adb("shell", "dumpsys", "activity", "activities"):
            break
    else:
        raise RuntimeError("The window did not close")
    time.sleep(away)
    stays(before, "window closed")
    adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")
    wait_for("Start", seconds=40)
    stays(before, "window opened again")
    picture(name)


def change_keyboard():
    before = program()
    other = next(name for name in adb("shell", "ime", "list", "-s", "-a").split() if "inputmethod.latin" in name)
    adb("shell", "ime", "set", other)
    time.sleep(3)
    adb("shell", "ime", "set", f"{APP}/.Keyboard")
    time.sleep(4)
    stays(before, "keyboard changed")
    picture("10b-keyboard-again")


def open_recording():
    """The real engines turn a file into text. It needs no microphone."""
    adb("push", SPEECH, "/sdcard/Download/speech.wav")
    # Android only shows files that it has read once.
    print(adb("shell", "content", "call", "--uri", "content://media", "--method", "scan_volume", "--arg", "external_primary", check=False).strip())
    tap("History")
    tap("Import audio")
    time.sleep(3)
    picture("12-files")
    # The list of recent files can stay empty. The folders always work.
    for way in ([], ["Show roots", "Downloads"], ["Show roots", "Audio"], ["Show roots", "(?i).*(sdk|gphone|android sdk).*", "Download"]):
        try:
            for step in way:
                tap(step, seconds=8)
            tap("speech.*", seconds=8)
            break
        except RuntimeError as error:
            print("Not found:", way, error)
    else:
        raise RuntimeError("Android does not show the sound file")
    start = time.time()
    text = wait_for("(?i).*coffee.*", seconds=240)[0]
    print(f"Recording: text after {time.time() - start:.1f} s: {text}")
    picture("13-text")
    tap("Save to History")
    time.sleep(2)
    picture("14-history")
    if not any("coffee" in text.lower() for text, _ in nodes()):
        raise RuntimeError("The text is not in the history")


def main():
    global recording
    adb("install", "-r", APK)
    adb("shell", "pm", "grant", APP, "android.permission.RECORD_AUDIO")
    camera = threading.Thread(target=film)
    camera.start()
    voice.start()
    try:
        for attempt in range(5):
            adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")
            try:
                wait_for("Start", seconds=25)
                break
            except RuntimeError:
                # Now and then a web view that opens right after the boot never tells what it shows.
                if attempt == 4:
                    raise
                adb("shell", "am", "force-stop", APP)
        time.sleep(1)
        picture("1-welcome")
        if os.environ.get("PROBE"):
            tap("Start")
            tap("Skip")
            wait_for("Test")
            voice.speak()
            tap("Test")
            print("Microphone:", wait_for("Continue", "Try again", seconds=30)[0])
            return
        close_and_reopen("1b-reopened")
        tap("Start")
        wait_for("Download .*")
        picture("2-download")
        tries = 0
        tap("Download .*")
        time.sleep(15)
        picture("3-downloading")
        # The download goes on without the window.
        if "app.riplet.android/.Working" not in adb("shell", "dumpsys", "activity", "services", APP):
            raise RuntimeError("The download has no service")
        close_and_reopen("3b-reopened", away=20)
        tap("Start")
        # Right after the boot the network may not be there yet. People tap again, too.
        while wait_for("All set", "Cannot download.*", seconds=600)[0] != "All set":
            tries += 1
            if tries == 5:
                raise RuntimeError("The download does not start")
            time.sleep(10)
            tap("Download .*")
            time.sleep(5)
        picture("4-ready")
        tap("Continue")
        wait_for("Test")
        hears = not os.environ.get("SKIP_MICROPHONE")
        if not hears:
            tap("Skip")
        else:
            # Riplet listens for three seconds only, so this is not the whole sentence.
            voice.speak()
            tap("Test")
            picture("5-microphone")
            heard = wait_for("Continue", "Try again", seconds=20)[0]
            picture("6-heard")
            print("Microphone:", heard)
            hears = heard == "Continue"
            tap("Continue" if hears else "Skip")
        wait_for("Turn on Riplet")
        picture("7-access")
        tap("Turn on Riplet")
        time.sleep(2)
        picture("8-system-settings")
        adb("shell", "ime", "enable", f"{APP}/.Keyboard")
        adb("shell", "am", "start", "-n", f"{APP}/.MainActivity")
        wait_for("Choose Riplet")
        adb("shell", "ime", "set", f"{APP}/.Keyboard")
        wait_for("Riplet can type")
        picture("9-allowed")
        tap("Continue")
        wait_for("Tap and speak")

        width, height = (int(n) for n in re.findall(r"(\d+)x(\d+)", adb("shell", "wm", "size"))[-1])
        density = int(re.findall(r"\d+", adb("shell", "wm", "density"))[-1]) / 160
        # The text field has no text, but the key covers it.
        if "mInputShown=true" not in adb("shell", "dumpsys", "input_method"):
            left, top, right, bottom = wait_for("Tap and speak")[1]
            adb("shell", "input", "tap", str((left + right) // 2), str(bottom + int(90 * density)))
        time.sleep(4)
        picture("10-keyboard")
        change_keyboard()
        # The microphone of the emulator often only gives errors. Then nobody can dictate here.
        if not hears:
            print("::warning::The emulator has no working microphone, so the keyboard was not tested with a voice.")
            tap("Skip")
            time.sleep(2)
            open_recording()
            for page in ("Insights", "Settings"):
                tap(page)
                time.sleep(1.5)
                picture(f"16-{page.lower()}")
            return
        # The keyboard is a window of its own, so the big button is found by its place.
        bars = [int(n) for n in re.findall(r"type=navigationBars frame=\[\d+,(\d+)\]", adb("shell", "dumpsys", "window"))]
        bottom = min([bar for bar in bars if bar > height // 2] or [height])
        button = (str(width // 2), str(int(bottom - 50 * density)))
        for turn in (1, 2):
            adb("shell", "input", "tap", *button)
            time.sleep(1)
            speak()
            picture(f"11-speaking-{turn}")
            adb("shell", "input", "tap", *button)
            start = time.time()
            if turn == 1:
                wait_for("Works in every app", seconds=180)
                print(f"First dictation: text after {time.time() - start:.1f} s")
                picture("12-done")
                tap("Done")
                time.sleep(2)
                picture("13-home")
                tap("Dictionary")
                tap("Add word")
                time.sleep(3)
                picture("14-other-field")
            else:
                time.sleep(20)
                picture("15-typed")
        adb("shell", "input", "keyevent", "BACK")
        for page in ("History", "Insights", "Settings"):
            tap(page)
            time.sleep(1.5)
            picture(f"16-{page.lower()}")
            print(page, [text for text, _ in nodes() if text])
    finally:
        recording = False
        adb("shell", "pkill", "-2", "screenrecord", check=False)
        camera.join(timeout=30)
        (OUT / "log.txt").write_text(adb("logcat", "-d", "-v", "time", check=False))
        parts = sorted(adb("shell", "ls /sdcard/part*.mp4", check=False).split())
        for part in parts:
            adb("pull", part, str(OUT), check=False)


main()
