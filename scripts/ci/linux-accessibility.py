"""Use the AT-SPI tree on a private Xvfb display with the disposable account."""

import os
import re
import subprocess
import sys
import time
from pathlib import Path

import pyatspi as ax


if not os.environ.get("DISPLAY") or os.environ.get("ROUTESMITH_TEST_DISPLAY") != os.environ["DISPLAY"]:
    raise SystemExit("Run this driver through the isolated Xvfb wrapper.")
window = sys.argv[1]
speech = Path(sys.argv[2]) if len(sys.argv) > 2 else None
last_message_id = 0
if speech:
    # Orca and this driver both query the tree during the review redraw.
    # Allow for slow AT-SPI round trips on emulated WebKit.
    from gi.repository import Atspi

    Atspi.set_timeout(15000, 15000)
desktop = ax.Registry.getDesktop(0)
controls = (ax.ROLE_PUSH_BUTTON, ax.ROLE_TOGGLE_BUTTON, ax.ROLE_CHECK_BOX, ax.ROLE_SLIDER)


def walk(node, in_document=False):
    try:
        # GTK's native Close button and the History dialog's Close button
        # share a name. Only WebKit document controls are test targets.
        role = node.getRole()
        in_document = in_document or role == ax.ROLE_DOCUMENT_WEB
        if in_document and role in controls:
            yield node
        for child in node:
            if child:
                yield from walk(child, in_document)
    except Exception:
        # A document can be replaced while we walk it. The next poll starts
        # at the desktop again and still requires the exact accessible name.
        return


def wait(name, *, focused=False, pressed=None):
    deadline = time.monotonic() + 30
    names = []
    reason = "absent"
    while time.monotonic() < deadline:
        names = []
        for node in walk(desktop):
            try:
                label = node.name or ""
                names.append(label[:60])
                if label != name:
                    continue
                state = node.getState()
                if not state.contains(ax.STATE_ENABLED):
                    reason = "disabled"
                    continue
                if focused and not state.contains(ax.STATE_FOCUSED):
                    reason = "not focused"
                    continue
                if pressed is not None:
                    if node.getRole() != ax.ROLE_TOGGLE_BUTTON:
                        reason = "wrong toggle role"
                        continue
                    if (state.contains(ax.STATE_PRESSED) or state.contains(ax.STATE_CHECKED)) != pressed:
                        reason = "wrong toggle state"
                        continue
                print(node.getRoleName(), label, flush=True)
                return node
            except Exception:
                # The matching control can detach between the name and state calls.
                continue
        time.sleep(0.25)
    raise RuntimeError(
        f"No ready control named {name!r} (focused={focused}, pressed={pressed}): "
        f"{reason}. Last offline controls: {names[-12:]!r}"
    )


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
                spoken = " ".join(re.sub("<[^>]+>", "", message).split())
                if text in spoken:
                    last_message_id = int(message_id)
                    print("Spoken", last_message_id, spoken, flush=True)
                    return
        time.sleep(0.1)
    # The runner has no external speaker or microphone. Keep a short excerpt
    # of the synthetic account's protocol so a CI failure can be diagnosed.
    canceled = set(re.findall(r"REPLY:\|703-(\d+)", log))
    for message, message_id in queued[-6:]:
        state = "ended" if message_id in done else "canceled" if message_id in canceled else "queued"
        excerpt = " ".join(re.sub("<[^>]+>", "", message).split())[:120]
        print("Speech", message_id, state, repr(excerpt), flush=True)
    raise RuntimeError(f"No completed announcement for {text!r} after {last_message_id}")


def check_window():
    active = subprocess.check_output(["xdotool", "getwindowfocus"], text=True).strip()
    if active != window:
        raise RuntimeError("The offline window lost focus")


def capture_library():
    directory = os.environ.get("ROUTESMITH_CAPTURE_DIR")
    if not directory or speech:
        return
    import gi

    gi.require_version("Gdk", "3.0")
    gi.require_version("GdkX11", "3.0")
    from gi.repository import Gdk, GdkX11

    # AT-SPI can announce the controls before the WebView's next paint.
    # Read just the decorated app XID in private Xvfb, never the desktop.
    time.sleep(0.5)
    check_window()
    display = Gdk.Display.open(os.environ["DISPLAY"])
    target = GdkX11.X11Window.foreign_new_for_display(display, int(window))
    if not target or not target.is_viewable():
        raise RuntimeError("Offline library window is unavailable for capture")
    width, height = target.get_width(), target.get_height()
    image = Gdk.pixbuf_get_from_window(target, 0, 0, width, height)
    path = Path(directory) / "window-linux.png"
    if not image or not image.savev(str(path), "png", [], []):
        raise RuntimeError("Failed to capture the decorated offline library window")
    print(f"Captured offline library at {width} x {height}", flush=True)


def key(name):
    check_window()
    subprocess.run(["xdotool", "key", name], check=True)


def expect_focus(name):
    wait(name, focused=True)
    announcement(name + " push button")


def press(name, key_name="Return"):
    wait(name).queryComponent().grabFocus()
    control = wait(name, focused=True)
    if control.getRole() == ax.ROLE_TOGGLE_BUTTON:
        # Orca versions order the toggle role and state differently.
        # Check the name in speech and the resulting state in AT-SPI.
        announcement(name)
    elif control.getRole() == ax.ROLE_CHECK_BOX:
        announcement(name + " check box checked")
    else:
        announcement(name + " push button")
    key(key_name)


def dismiss(first, origin):
    expect_focus(first)
    key("Escape")
    expect_focus(origin)


if not wait("Open offline library").queryAction().doAction(0):
    raise RuntimeError("Failed to open the offline library")
wait("View River meadows Road cycling · Tyniec")
wait("List", pressed=True)
capture_library()
press("Grid")
wait("Grid", pressed=True)
wait("Select River meadows")
press("Map")
wait("Map", pressed=True)
press("Show only River meadows")
wait("Show all tracks")
press("Show all")
wait("Show only River meadows")
press("List")
wait("List", pressed=True)

press("Settings")
press("Automation")
press("How it works")
dismiss("Done", "How it works")
press("Connections")
press("Back to library")
wait("Analyze routes…")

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
dismiss("Cancel", "Apply 2 edits")

# A second Compare copies button exists inside the quick comparison. Reach
# it by tabbing from the safe action rather than targeting the page behind it.
press("Compare copies")
expect_focus("Keep both for now")
key("Tab")
expect_focus("Compare copies")
key("Return")
press("Review deletion…")
wait("Delete older copy")
dismiss("Cancel", "Review deletion…")
press("Back")
wait("Apply 2 edits")

press("History")
press("Run details")
press("Close")
expect_focus("Run details")
press("Back to library")
wait("View River meadows Road cycling · Tyniec")
print("Verified Library views, Settings, Full Auto, Review, comparison cancellation and History.")
