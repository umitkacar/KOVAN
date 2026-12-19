"""The iTerm2 launcher keeps a chosen profile's font and colours (#149). Runs without iTerm2 installed."""
import importlib.util
from pathlib import Path

path = Path(__file__).resolve().parent.parent / "examples" / "iterm2-desk.py"
spec = importlib.util.spec_from_file_location("iterm2_desk", path)
desk = importlib.util.module_from_spec(spec)
spec.loader.exec_module(desk)

ALWAYS = {"set_mouse_reporting", "set_mouse_reporting_allow_mouse_wheel", "set_allow_title_setting"}
LOOK = {"set_name", "set_normal_font", "set_background_color", "set_foreground_color"}

chosen = dict(desk.desk_settings("KOVAN-shared", 14))
assert set(chosen) == ALWAYS, f"a profile must keep its own look, got {sorted(chosen)}"
assert chosen["set_allow_title_setting"] is False and chosen["set_mouse_reporting"] is True

default = dict(desk.desk_settings(None, 18))
assert set(default) == ALWAYS | LOOK, sorted(default)
assert default["set_normal_font"] == "Menlo-Regular 18"
assert default["set_background_color"] == (16, 19, 24)

source = path.read_text()
assert "**chosen" in source and source.count("profile_customizations=custom") == 2, "both open paths pass the profile"
print("PASS  iTerm2 launcher: --profile keeps the profile's font and colours; default look unchanged")
