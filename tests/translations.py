"""Check the English source strings and Italian widget catalog without running Plasma."""

import ast
import json
from pathlib import Path
import re

UI = Path(__file__).resolve().parents[1] / "plasmoid/contents/ui"

# Untranslated brands, shared terms, method and page IDs, locale and format strings.
SHARED = {
    "AirPods", "PlasmaPods", "Demo", "Firmware", "Firmware 2", "Software", "Standard",
    "Set", "SetFor", "SerialNumbers", "Wait", "Translations.js", "StoreProcess.qml", "Pacman",
    "Audio", "Profiles", "Hardware", "Desktop", "Nearby", "History", "Diagnostics", "Updates", "Setup", "UpdateStatus", "CheckUpdates",
    "English", "Italiano", "HH:mm:ss",
}

# Returned over D-Bus. Removing one of these would silently show a generic error.
ERRORS = {
    "AirPods did not confirm the listening mode", "AirPods disconnected",
    "AirPods output unavailable", "AirPods selected a different listening mode",
    "Application already assigned", "Audio output unavailable", "Battery history unavailable",
    "Bluetooth connection failed",
    "Command unavailable", "Connection timed out", "Controls unavailable",
    "Could not apply listening profile", "Could not check for updates.", "Could not disconnect",
    "Could not request proximity keys",
    "Could not restore listening settings", "Could not save settings", "Could not send command",
    "Device changed", "Device unavailable", "Disconnection timed out", "Invalid AirPods name",
    "Invalid application ID",
    "Invalid audio value", "Invalid path", "Invalid value", "Listening mode change in progress",
    "Listening mode unavailable", "No per-user updater", "No response",
    "Play audio from a single app on these AirPods",
    "Save this profile first", "Service busy", "Session ended", "Settings unavailable",
}


def nonempty(value):
    return isinstance(value, str) and value.strip()


def validate_entry(key, value):
    if not all(map(nonempty, (key, value))):
        raise ValueError(f"empty translation for {key!r}")
    if key == value and key != "No":
        raise ValueError(f"unchanged Italian translation for {key!r}")


def catalog(entries):
    result = {}
    for key, value in entries:
        if key in result:
            raise ValueError(f"duplicate Italian translation for {key!r}")
        validate_entry(key, value)
        result[key] = value
    return result


QML_STRINGS = re.compile(
    r"""//[^\n]*|/\*.*?\*/|
        (?P<direct>\btranslate\s*\(\s*)?
        (?P<literal>"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')""",
    re.VERBOSE | re.DOTALL,
)


def widget_keys():
    # Also cover labels translated indirectly through repeaters, menus and arrays.
    keys = {"in ear", "out of ear", "in case", "disconnected", "unconfirmed", "widget default"}
    for path in UI.glob("*.qml"):
        for match in QML_STRINGS.finditer(path.read_text(encoding="utf-8")):
            if match["literal"] is None:  # Comment
                continue
            key = ast.literal_eval(match["literal"])
            label = key[:1].isupper() and key not in SHARED
            if match["direct"] or label:
                keys.add(key)
    return keys


if __name__ == "__main__":
    source = (UI / "Translations.js").read_text(encoding="utf-8")
    translations = json.loads(source.split("=", 1)[1], object_pairs_hook=catalog)
    missing = (widget_keys() | ERRORS) - translations.keys()
    if missing:
        raise SystemExit(f"Missing Italian translations: {sorted(missing)}")
    print(f"Verified {len(translations)} Italian translations, including menu labels and service errors")
