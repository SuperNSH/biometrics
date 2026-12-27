#!/usr/bin/env python3
import json
import os
import subprocess
import sys
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = "com.longbridge.nsh.host"
FAILURES = []


def simctl(*args):
    return subprocess.run(["xcrun", "simctl", *args], capture_output=True, text=True, timeout=600)


def touch_id_device():
    available = json.loads(simctl("list", "-j").stdout)
    runtimes = [r for r in available["runtimes"] if r.get("isAvailable") and r["platform"] == "iOS"]
    kind = "com.apple.CoreSimulator.SimDeviceType.iPhone-SE-3rd-generation"
    for runtime in sorted(runtimes, key=lambda r: [int(p) for p in r["version"].split(".")], reverse=True):
        created = simctl("create", "biometrics-test", kind, runtime["identifier"])
        if created.returncode == 0:
            print(f"Touch ID simulator on {runtime['name']}", flush=True)
            return created.stdout.strip()
    sys.exit("no iOS runtime here can make a Touch ID simulator")


def inside(udid, *args):
    return simctl("spawn", udid, *args).stdout


def enrollment(udid, on):
    inside(udid, "notifyutil", "-s", "com.apple.BiometricKit.enrollmentChanged", "1" if on else "0")
    inside(udid, "notifyutil", "-p", "com.apple.BiometricKit.enrollmentChanged")


def match(udid):
    inside(udid, "notifyutil", "-p", "com.apple.BiometricKit_Sim.fingerTouch.match")


def host_running(udid):
    return HOST in inside(udid, "launchctl", "list")


def matching(udid, delay):
    def actor(stop):
        while not stop.is_set() and not host_running(udid):
            stop.wait(0.5)
        stop.wait(delay)
        while not stop.is_set():
            match(udid)
            stop.wait(2)

    return actor


def run(udid, name, actor=None):
    print(f"::group::{name}", flush=True)
    simctl("terminate", udid, HOST)
    stop = threading.Event()
    thread = threading.Thread(target=actor, args=(stop,)) if actor else None
    if thread:
        thread.start()
    code = subprocess.run(
        ["nsh", "test", f"tests/{name}.test.tsx", "--target", "ios", "--device", udid], cwd=HERE
    ).returncode
    stop.set()
    if thread:
        thread.join()
    print("::endgroup::", flush=True)
    if code != 0:
        FAILURES.append(f"{name}: nsh test exited with {code}")
        print(f"::error::{name}: nsh test exited with {code}", flush=True)


def main():
    udid = touch_id_device()
    simctl("boot", udid)
    simctl("bootstatus", udid)
    enrollment(udid, False)
    run(udid, "ios-unenrolled")
    enrollment(udid, True)
    run(udid, "finger", matching(udid, 0))
    run(udid, "timeout")
    run(udid, "stop", matching(udid, 14))
    if FAILURES:
        sys.exit("\n".join(FAILURES))


if __name__ == "__main__":
    main()
