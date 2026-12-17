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
controls = (ax.ROLE_PUSH_BUTTON, ax.ROLE_TOGGLE_BUTTON, ax.ROLE_CHECK_BOX,
            ax.ROLE_SLIDER, ax.ROLE_COMBO_BOX, ax.ROLE_ENTRY)
surfaces = (ax.ROLE_DOCUMENT_WEB, ax.ROLE_DIALOG)
first_route = "View River meadows Road cycling · Tyniec"


def walk(node, in_document=False):
    try:
        # GTK's native Close button and the History dialog's Close button
        # share a name. Only WebKit document controls are test targets.
        role = node.getRole()
        in_document = in_document or role == ax.ROLE_DOCUMENT_WEB
        if in_document and role in controls + surfaces:
            yield node
        for child in node:
            if child:
                yield from walk(child, in_document)
    except Exception:
        # A document can be replaced while we walk it. The next poll starts
        # at the desktop again and still requires the exact accessible name.
        return


def wait(name, *, focused=False, pressed=None, role=None, timeout=30, enabled=True):
    deadline = time.monotonic() + timeout
    names = []
    reason = "absent"
    while time.monotonic() < deadline:
        names = []
        for node in walk(desktop):
            try:
                label = node.name or ""
                names.append(label[:60])
                if label != name or (role is not None and node.getRole() != role):
                    continue
                if role in surfaces:
                    print(node.getRoleName(), label, flush=True)
                    return node
                state = node.getState()
                if bool(state.contains(ax.STATE_ENABLED)) != enabled:
                    reason = "disabled" if enabled else "still enabled"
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


def viewport(width, height):
    """Resize the private GTK window by the WebKit content delta, excluding decorations."""
    check_window()
    document = wait("Routesmith", role=ax.ROLE_DOCUMENT_WEB).queryComponent()
    actual = tuple(document.getSize())
    if actual != (width, height):
        geometry = subprocess.check_output(
            ["xdotool", "getwindowgeometry", "--shell", window], text=True
        )
        outer = dict(re.findall(r"^(WIDTH|HEIGHT)=(\d+)$", geometry, re.M))
        target_width = int(outer["WIDTH"]) + width - actual[0]
        target_height = int(outer["HEIGHT"]) + height - actual[1]
        if not (width <= target_width <= 1600 and height <= target_height <= 1080):
            raise RuntimeError(f"Unexpected WebKit viewport {actual}, GTK geometry {outer}")
        subprocess.run(["xdotool", "windowsize", window, str(target_width), str(target_height)], check=True)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            time.sleep(0.1)
            actual = tuple(document.getSize())
            if actual == (width, height):
                break
        else:
            raise RuntimeError(f"Expected {width} x {height} content, got {actual}")
    if speech:
        # WebKit reports the new size before Orca has processed the page
        # change. Moving focus immediately can merge the first control's
        # name with its row or lose the event entirely. Allow a quiet
        # interval, then still require the exact completed announcement.
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            size = speech.stat().st_size
            time.sleep(0.75)
            if speech.stat().st_size == size:
                break
    check_window()
    print(f"Verified WebKit viewport {width} x {height}", flush=True)


def verify_units(distance, ascent):
    # WebKit includes the distance and elevation in the accessible name of
    # each route's list item, independently of the visible Settings choice.
    row = wait(first_route).parent
    if row.getRole() != ax.ROLE_LIST_ITEM or not re.search(
        rf"\b{distance}\b.*\b{ascent}\b", row.name
    ):
        raise RuntimeError(f"Expected {distance} and {ascent} in the route row, got {row.name!r}")
    print("Verified route units:", row.name, flush=True)


def expect_focus(name):
    wait(name, focused=True)
    announcement(name + " push button")


def focus(name):
    wait(name).queryComponent().grabFocus()
    control = wait(name, focused=True)
    if control.getRole() == ax.ROLE_TOGGLE_BUTTON:
        # Orca versions order the toggle role and state differently.
        # Check the name in speech and the resulting state in AT-SPI.
        announcement(name)
    elif control.getRole() == ax.ROLE_CHECK_BOX:
        state = "checked" if control.getState().contains(ax.STATE_CHECKED) else "not checked"
        announcement(f"{name} check box {state}")
    elif control.getRole() == ax.ROLE_ENTRY:
        announcement(name + " entry")
    elif control.getRole() == ax.ROLE_COMBO_BOX:
        announcement(name)
    else:
        announcement(name + " push button")
    return control


def press(name, key_name="Return"):
    focus(name)
    key(key_name)


def check_library_counts():
    # WebKitGTK's Orca script consumes single letters as structural shortcuts.
    # Toggle only within the disposable reader session on our private display.
    item = "Select River meadows"
    search = "Search routes"
    focus(item)
    check_window()
    subprocess.run(["xdotool", "key", "--delay", "250", "Insert+z"], check=True)
    announcement("Structural navigation keys off")
    key("space")
    announcement("9 matching routes · 1 selected")
    wait(item, focused=True)

    focus(search)
    check_window()
    subprocess.run(["xdotool", "type", "--delay", "90", "meadows"], check=True)
    announcement("2 matching routes · 1 selected")
    if wait(search, focused=True).queryText().getText(0, -1) != "meadows":
        raise RuntimeError("Search did not receive the typed filter")
    key("ctrl+a")
    key("BackSpace")
    announcement("9 matching routes · 1 selected")
    wait(search, focused=True)
    press(item, "space")
    announcement("9 matching routes · 0 selected")
    wait(item, focused=True)


def choose_miles():
    # Orca can consume single-letter shortcuts in browse mode. Ask WebKit
    # for the named option rather than typing into a closed native select.
    name = "Distance and elevation"
    combo = focus(name)
    for menu in combo:
        if not menu or menu.getRole() != ax.ROLE_MENU:
            continue
        for index, option in enumerate(menu):
            if not option or option.name != "Miles & feet":
                continue
            for select in (
                lambda: menu.querySelection().selectChild(index),
                lambda: option.queryAction().doAction(0),
            ):
                check_window()
                try:
                    select()
                except Exception as error:
                    # The WebKit/AT-SPI bridge may not implement one of these interfaces.
                    print("WebKit option selection unavailable:", error, flush=True)
                    continue
                try:
                    wait("Save changes", timeout=2)
                except RuntimeError:
                    continue
                print("Selected Miles & feet via AT-SPI", flush=True)
                return

    # Some GTK versions expose the options only in the open native popup.
    # Send the complete interaction to the focused combo on private Xvfb.
    wait(name, focused=True)
    check_window()
    subprocess.run(["xdotool", "key", "--delay", "180", "space", "End", "Return"], check=True)


def dismiss(first, origin):
    expect_focus(first)
    key("Escape")
    expect_focus(origin)


def confirm(action, outcome):
    # Both the launch action and the approval use the same label. Advance
    # inside the dialog from the initially focused safe action.
    expect_focus("Cancel")
    key("Tab")
    expect_focus(action)
    key("Return")
    wait(outcome, role=ax.ROLE_DIALOG)


if not wait("Open offline library").queryAction().doAction(0):
    raise RuntimeError("Failed to open the offline library")
wait("List", pressed=True)
viewport(1440, 940)
verify_units("km", "m")
capture_library()
if speech:
    check_library_counts()
press("Grid")
wait("Grid", pressed=True)
wait("Select River meadows")
press("Map")
wait("Map", pressed=True, focused=True)
# Map replaces the view switcher. Let Orca finish announcing the new
# selection before moving focus to the first track in the new panel.
announcement("Map toggle button pressed")
press("Show only River meadows")
wait("Show all tracks")
press("Show all")
wait("Show only River meadows")
press("List")
wait("List", pressed=True, focused=True)
announcement("List toggle button pressed")

viewport(1280, 800)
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

# The disposable provider saves just the description and stop. Require both
# verified outcomes from the real History path before returning to Library.
press("Apply 2 edits")
confirm("Apply 2 edits", "Changes verified")
press("View history")
press("Restore changes…")
wait("Restore earlier values?", role=ax.ROLE_DIALOG)
press("Preview restore")
# The field count must be heard before Cancel. Reading the entire journal
# entry here can delay the first focused control by more than 20 seconds.
announcement("Restore 2 fields on 1 route")
confirm("Restore changes", "Restore complete")
press("View history")
press("Close")
press("Back to library")
wait(first_route)

press("History")
press("Run details")
press("Close")
expect_focus("Run details")
press("Back to library")
wait(first_route)

viewport(1024, 720)
press("Menu")
# The drawer enters the tree before the focused item reaches Orca.
# Dismissing on mere presence can merge both focus events into one.
expect_focus("Close menu")
key("Escape")
expect_focus("Menu")
key("Return")
expect_focus("Close menu")
press("Settings")
choose_miles()
press("Save changes")
# Saving temporarily renames the button. Wait for the clean state
# before navigating, even on runs with speech turned off.
wait("Save changes", enabled=False)
press("Connections")
press("Back to library")
verify_units("mi", "ft")
press("Map")
wait("Map", pressed=True, focused=True)
wait("Show only River meadows")
press("List")
wait("List", pressed=True, focused=True)
verify_units("mi", "ft")
print("Verified Library, Settings, Full Auto, Review, comparison cancellation, save, restore and History.")
