"""Uses the real app in an Android emulator like a person: introduction, download, keyboard, one
dictation. Leaves pictures, a video and the texts in a folder.

Usage: python3 scripts/test-android.py <app.apk> <speech.wav> <output folder>
The emulator has to run with `-grpc 8554`, see .github/workflows/android.yml. That is how it hears the
speech, and it needs `pip install grpcio-tools`.
"""
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
import wave
from pathlib import Path

import grpc
from grpc_tools import protoc

APK, SPEECH, OUT = sys.argv[1], sys.argv[2], Path(sys.argv[3])
APP = "app.riplet.android"
OUT.mkdir(parents=True, exist_ok=True)
recording = True

STUBS = tempfile.mkdtemp()
PROTOS = f"{os.environ['ANDROID_HOME']}/emulator/lib"
WELL_KNOWN = str(Path(protoc.__file__).parent / "_proto")
if protoc.main(["", f"-I{PROTOS}", f"-I{WELL_KNOWN}", f"--python_out={STUBS}", f"--grpc_python_out={STUBS}", "emulator_controller.proto"]):
    sys.exit("The description of the emulator does not compile.")
sys.path.insert(0, STUBS)
import emulator_controller_pb2 as emulator  # noqa: E402
import emulator_controller_pb2_grpc as emulator_grpc  # noqa: E402

phone = emulator_grpc.EmulatorControllerStub(grpc.insecure_channel("localhost:8554"))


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


def speak(seconds=60):
    with wave.open(SPEECH) as file:
        assert (file.getnchannels(), file.getsampwidth()) == (1, 2)
        rate, sound = file.getframerate(), file.readframes(file.getnframes())
    kind = emulator.AudioFormat(samplingRate=rate, channels=emulator.AudioFormat.Mono, format=emulator.AudioFormat.AUD_FMT_S16)
    step = rate // 50 * 2
    # The emulator takes each piece when the phone asks for it.
    phone.injectAudio((emulator.AudioPacket(format=kind, audio=sound[start:start + step]) for start in range(0, len(sound), step)), timeout=seconds)


def say_hello():
    # Riplet may have heard enough before the end.
    try:
        speak(seconds=12)
    except grpc.RpcError as error:
        print("Microphone check:", error.code())


def main():
    global recording
    adb("install", "-r", APK)
    adb("shell", "pm", "grant", APP, "android.permission.RECORD_AUDIO")
    camera = threading.Thread(target=film)
    camera.start()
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
        tap("Start")
        wait_for("Download .*")
        picture("2-download")
        tap("Download .*")
        time.sleep(15)
        picture("3-downloading")
        wait_for("All set", seconds=600)
        picture("4-ready")
        tap("Continue")
        wait_for("Test")
        voice = threading.Thread(target=say_hello)
        voice.start()
        tap("Test")
        time.sleep(1)
        picture("5-microphone")
        voice.join()
        heard = wait_for("Continue", "Try again", seconds=20)[0]
        picture("6-heard")
        print("Microphone:", heard)
        tap("Continue" if heard == "Continue" else "Skip")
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
        # The keyboard is a window of its own, so the big button is found by its place.
        bars = [int(n) for n in re.findall(r"type=navigationBars frame=\[\d+,(\d+)\]", adb("shell", "dumpsys", "window"))]
        bottom = min([bar for bar in bars if bar > height // 2] or [height])
        button = (str(width // 2), str(int(bottom - 50 * density)))
        for turn in (1, 2):
            adb("shell", "input", "tap", *button)
            time.sleep(1)
            speak()
            picture(f"11-speaking-{turn}")
            time.sleep(1)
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
