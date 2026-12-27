#!/usr/bin/env python3
import os
import re
import subprocess
import sys
import threading
import time
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = "com.longbridge.nsh.host"
PIN = "1234"
FAILURES = []


def adb(*args):
    try:
        return subprocess.run(["adb", *args], capture_output=True, text=True, timeout=120).stdout
    except subprocess.TimeoutExpired:
        return ""


def shell(command):
    return adb("shell", command)


def sdk():
    return int(shell("getprop ro.build.version.sdk").strip())


def host_pid():
    return shell(f"pidof {HOST}").strip()


def touch():
    adb("emu", "finger", "touch", "1")


def prompt_window():
    return bool(re.search(r"BiometricPrompt", shell("dumpsys window windows")))


def nodes():
    shell("rm -f /sdcard/ui.xml; uiautomator dump /sdcard/ui.xml")
    dumped = shell("cat /sdcard/ui.xml")
    try:
        root = ET.fromstring(dumped[dumped.index("<?xml"):])
    except (ValueError, ET.ParseError):
        return []
    found = []
    for node in root.iter("node"):
        bounds = re.match(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]", node.get("bounds", ""))
        if bounds:
            left, top, right, bottom = map(int, bounds.groups())
            text = node.get("text") or node.get("content-desc") or ""
            found.append((text.strip(), node.get("class", ""), (left + right) // 2, (top + bottom) // 2))
    return found


def tap(found, pattern):
    for text, _, x, y in found:
        if re.fullmatch(pattern, text, re.IGNORECASE):
            shell(f"input tap {x} {y}")
            return True
    return False


def has_field(found):
    return any("EditText" in kind for _, kind, _, _ in found)


def type_pin():
    shell(f"input text {PIN}")
    shell("input keyevent 66")


def enrolled():
    return re.search(r'"count":\s*[1-9]', shell("dumpsys fingerprint")) is not None


def focus():
    return "\n".join(re.findall(r"m(?:CurrentFocus|FocusedApp)=.*", shell("dumpsys window")))


def unlock():
    shell("input keyevent KEYCODE_WAKEUP")
    shell("wm dismiss-keyguard")
    time.sleep(1)
    if has_field(nodes()):
        type_pin()
        time.sleep(1)


def enroll():
    shell("settings put global hide_error_dialogs 1")
    shell("am force-stop com.android.settings")
    unlock()
    if sdk() >= 28:
        shell("am start -a android.settings.FINGERPRINT_ENROLL")
    else:
        adb("root")
        adb("wait-for-device")
        shell("am start -n com.android.settings/.fingerprint.FingerprintEnrollIntroduction")
    time.sleep(3)
    last = None
    for _ in range(60):
        if enrolled():
            break
        found = nodes()
        if tap(found, r"wait"):
            pass
        elif has_field(found):
            type_pin()
        elif not tap(found, r"next|start|continue|i agree|agree|more|done|got it|ok"):
            touch()
        seen = [text for text, _, _, _ in found if text]
        if seen != last:
            print(focus().replace("\n", " "), seen, flush=True)
            last = seen
        time.sleep(1.5)
    tap(nodes(), r"done")
    shell("input keyevent KEYCODE_HOME")
    if not enrolled():
        print(shell("dumpsys fingerprint"))
        print(nodes())
        sys.exit("could not enroll a fingerprint in the emulator")


def wait_for_host(stop):
    while not stop.is_set():
        if host_pid():
            return True
        time.sleep(0.5)
    return False


def touching(delay):
    def actor(stop, problems):
        if wait_for_host(stop):
            stop.wait(delay)
            while not stop.is_set():
                touch()
                stop.wait(2)

    return actor


def watching_the_prompt_close(stop, problems):
    if sdk() < 30 or not wait_for_host(stop):
        return
    shown = closed = False
    while not stop.is_set() and not closed:
        up = prompt_window()
        if up:
            shown = True
        elif shown and host_pid():
            closed = True
        stop.wait(0.5)
    if not shown:
        problems.append("no BiometricPrompt window appeared")
    elif not closed:
        problems.append("the BiometricPrompt window stayed up after the call ended")


def entering_the_pin(stop, problems):
    if not wait_for_host(stop):
        return
    while not stop.is_set():
        found = nodes()
        if has_field(found):
            type_pin()
        else:
            tap(found, r"use (pin|screen lock|password)")
        stop.wait(3)


def run(name, actor=None):
    print(f"::group::{name}", flush=True)
    shell(f"am force-stop {HOST}")
    shell("input keyevent KEYCODE_WAKEUP")
    shell("wm dismiss-keyguard")
    adb("logcat", "-c")
    stop = threading.Event()
    problems = []
    thread = threading.Thread(target=actor, args=(stop, problems)) if actor else None
    if thread:
        thread.start()
    code = subprocess.run(["nsh", "test", f"tests/{name}.test.tsx", "--target", "android"], cwd=HERE).returncode
    stop.set()
    if thread:
        thread.join()
    if code != 0:
        problems.append(f"nsh test exited with {code}")
    if problems:
        relevant = re.compile(r"biometric|fingerprint|nsh|exception|androidruntime", re.IGNORECASE)
        lines = [line for line in adb("logcat", "-d").splitlines() if relevant.search(line)]
        print("\n".join(lines[-80:]), flush=True)
    print("::endgroup::", flush=True)
    for problem in problems:
        FAILURES.append(f"{name}: {problem}")
        print(f"::error::{name}: {problem}", flush=True)


def main():
    shell("svc power stayon true")
    shell("settings put system screen_off_timeout 1800000")
    run("unenrolled")
    shell(f"locksettings set-pin {PIN}")
    run("no-finger")
    enroll()
    run("finger", touching(0))
    run("timeout", watching_the_prompt_close)
    run("stop", touching(14))
    run("credential", entering_the_pin)
    if FAILURES:
        sys.exit("\n".join(FAILURES))


if __name__ == "__main__":
    main()
