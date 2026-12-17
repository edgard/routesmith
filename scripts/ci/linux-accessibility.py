"""Use the AT-SPI tree on a private Xvfb display with the disposable account."""

import re
import subprocess
import sys
import time
from pathlib import Path

import pyatspi as ax


window = sys.argv[1]
speech = Path(sys.argv[2]) if len(sys.argv) > 2 else None
last_message_id = 0
if speech:
    # Orca and this driver both query the tree during the review redraw.
    # Allow for slow AT-SPI round trips on emulated WebKit.
    from gi.repository import Atspi

    Atspi.set_timeout(15000, 15000)
desktop = ax.Registry.getDesktop(0)
controls = (ax.ROLE_PUSH_BUTTON, ax.ROLE_CHECK_BOX, ax.ROLE_SLIDER)


def walk(node):
    try:
        if node.getRole() in controls:
            yield node
        for child in node:
            if child:
                yield from walk(child)
    except Exception:
        # A document can be replaced while we walk it. The next poll starts
        # at the desktop again and still requires the exact accessible name.
        return


def wait(name, *, focused=False):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        for node in walk(desktop):
            if node.name == name and node.getState().contains(ax.STATE_ENABLED):
                if focused and not node.getState().contains(ax.STATE_FOCUSED):
                    continue
                print(node.getRoleName(), node.name, flush=True)
                return node
        time.sleep(0.25)
    raise RuntimeError(f"No ready control named {name!r} (focused={focused})")


def announcement(text):
    global last_message_id
    if not speech:
        return
    # Speech Dispatcher 0.12 replies 225 with the queued message's ID.
    # Wait for END (702) for that ID, not merely BEGIN or CANCELED (703).
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        log = speech.read_text(errors="replace")
        done = set(re.findall(r"REPLY:\|702-(\d+)", log))
        queued = re.findall(r"DATA:\|<speak>(.*?)</speak>.*?REPLY:\|225-(\d+)", log, re.S)
        for message, message_id in queued:
            if int(message_id) > last_message_id and message_id in done:
                if text in re.sub("<[^>]+>", "", message):
                    last_message_id = int(message_id)
                    print("Spoken", last_message_id, text, flush=True)
                    return
        time.sleep(0.1)
    raise RuntimeError(f"No completed announcement for {text!r} after {last_message_id}")


def key(name):
    active = subprocess.check_output(["xdotool", "getwindowfocus"], text=True).strip()
    if active != window:
        raise RuntimeError("The offline window lost focus")
    subprocess.run(["xdotool", "key", name], check=True)


def press(name, key_name="Return"):
    wait(name).queryComponent().grabFocus()
    wait(name, focused=True)
    announcement("Title check box checked" if name == "Title" else name + " push button")
    key(key_name)


if not wait("Open offline library").queryAction().doAction(0):
    raise RuntimeError("Failed to open the offline library")
wait("View River meadows Road cycling · Tyniec")
press("Full Auto")
wait("Run Full Auto")
press("Library")
press("Analyze routes…")
press("Preview suggestions")
press("Review 8 routes")
wait("Inspect distance along route")
wait("Apply 3 edits")
press("Title", "space")
announcement("not checked")
press("Apply 2 edits")
wait("Cancel", focused=True)
announcement("Cancel push button")
key("Escape")
wait("Apply 2 edits", focused=True)
announcement("Apply 2 edits push button")
