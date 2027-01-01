"""Parse one Fara-7B or Fara 1.5 computer_use proposal. No browser, model or I/O required."""

from __future__ import annotations

import json
import math
from typing import Any, Callable, Mapping
from urllib.parse import urlsplit

_FARA_7B = {
    "left_click": {"coordinate"},
    "mouse_move": {"coordinate"},
    "type": {"coordinate", "text"},
    "key": {"keys"},
    "scroll": {"pixels"},
    "visit_url": {"url"},
    "web_search": {"query"},
    "history_back": set(),
    "pause_and_memorize_fact": {"fact"},
    "wait": {"time"},
    "terminate": {"status"},
}


# Microsoft's FaraBrowserComputerUse schema. A drag has one destination.
_FARA_15 = {
    **_FARA_7B,
    "type": {"text"},
    "terminate": {"answer"},
    "right_click": {"coordinate"},
    "double_click": {"coordinate"},
    "triple_click": {"coordinate"},
    "left_click_drag": {"coordinate"},
    "hscroll": {"pixels"},
    "ask_user_question": {"question"},
    "read_page_answer_question": {"question"},
}


def _unique_object(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise ValueError("Duplicate JSON field")
        obj[key] = value
    return obj


def _dimensions(size):
    if (
        not isinstance(size, (tuple, list))
        or len(size) != 2
        or any(type(n) is not int or not 1 <= n <= 65536 for n in size)
    ):
        raise ValueError("Expected two integer dimensions in 1..65536")
    return size


def _string(value):
    if not isinstance(value, str) or not value.strip() or "\x00" in value:
        return False
    # JSON escapes can decode to an isolated UTF-16 surrogate.
    return not any(0xD800 <= ord(ch) <= 0xDFFF for ch in value)


def _web_url(url):
    if any(c.isspace() or ord(c) < 32 or c == "\\" for c in url):
        raise ValueError("Invalid URL characters")
    parts = urlsplit(url)
    if (
        parts.scheme not in ("http", "https")
        or not parts.hostname
        or parts.username is not None
        or parts.port == 0
        or parts.netloc.endswith(":")
    ):
        raise ValueError("Expected an absolute HTTP(S) URL without credentials")


def parse_fara_action(
    output: str,
    *,
    screenshot_size: tuple[int, int] = (1428, 896),
    viewport_size: tuple[int, int] | None = None,
) -> dict[str, Any]:
    """Validate a single tagged or bare computer_use JSON call and return its arguments.

    Sizes are (width, height). Scale integer screenshot coordinates into viewport
    pixels, rounding down. Invalid or ambiguous proposals raise ValueError.
    """
    return _parse_action(output, _FARA_7B, screenshot_size, viewport_size)


def parse_fara15_action(
    output: str,
    *,
    screenshot_size: tuple[int, int] = (1440, 900),
    viewport_size: tuple[int, int] | None = None,
) -> dict[str, Any]:
    """Validate a Fara 1.5 browser proposal and return its arguments.

    The input grid defaults to 1440 by 900. Set screenshot_size to the actual
    coordinate space specified by the model prompt if different.
    """
    return _parse_action(output, _FARA_15, screenshot_size, viewport_size)


def _parse_action(output, fields, screenshot_size, viewport_size):
    source = _dimensions(screenshot_size)
    target = source if viewport_size is None else _dimensions(viewport_size)
    if not isinstance(output, str) or len(output) > 65536:
        raise ValueError("Expected a response of at most 65536 characters")
    payload = output.strip()
    if not payload.startswith("{"):
        if (
            payload.count("<tool_call") != 1
            or payload.count("</tool_call") != 1
            or not payload.endswith("</tool_call>")
        ):
            raise ValueError("Expected one final tool_call block")
        _, opening, contents = payload.partition("<tool_call>")
        if not opening:
            raise ValueError("Invalid tool_call block")
        payload = contents.removesuffix("</tool_call>")
    try:
        call = json.loads(payload, object_pairs_hook=_unique_object)
    except (RecursionError, ValueError):
        raise ValueError("Invalid or ambiguous tool call JSON") from None
    if (
        not isinstance(call, dict)
        or call.keys() != {"name", "arguments"}
        or call["name"] != "computer_use"
        or not isinstance(call["arguments"], dict)
    ):
        raise ValueError("Expected computer_use with an arguments object")
    args = call["arguments"]
    action = args.get("action")
    if not isinstance(action, str) or action not in fields:
        raise ValueError("Unsupported action")
    expected = fields[action] | {"action"}
    if fields is _FARA_7B and action == "type" and "press_enter" in args:
        expected.add("press_enter")
        if type(args["press_enter"]) is not bool:
            raise ValueError("Expected boolean press_enter")
    if args.keys() != expected:
        raise ValueError("Missing or unexpected action fields")
    if "coordinate" in args:
        point = args["coordinate"]
        if (
            not isinstance(point, list)
            or len(point) != 2
            or any(
                type(n) is not int or not 0 <= n < dim for n, dim in zip(point, source)
            )
        ):
            raise ValueError("Expected an integer point inside the screenshot")
        args["coordinate"] = [
            n * dst // src for n, src, dst in zip(point, source, target)
        ]
    for field in ("text", "query", "url", "fact", "question", "answer"):
        if field in args and not _string(args[field]):
            raise ValueError("Expected non-empty text")
    if action == "visit_url":
        _web_url(args["url"])
    if action == "key":
        keys = args["keys"]
        if not isinstance(keys, list) or not keys or not all(map(_string, keys)):
            raise ValueError("Expected a non-empty list of key names")
    if action in ("scroll", "hscroll", "wait"):
        amount = args["time" if action == "wait" else "pixels"]
        if (
            type(amount) not in (int, float)
            or not amount
            or abs(amount) > 2**53 - 1
            or not math.isfinite(amount)
            or (action == "wait" and amount < 0)
        ):
            raise ValueError("Invalid scroll distance or wait duration")
    if "status" in args and args["status"] not in ("success", "failure"):
        raise ValueError("Invalid termination status")
    return args


def dispatch_reviewed_click(
    output: str,
    *,
    screenshot_size: tuple[int, int],
    viewport_size: tuple[int, int],
    targets: Mapping[str, tuple[tuple[int, int, int, int], Callable[[], None]]],
    frame_id: str,
    current_frame: Callable[[], str],
    approve: Callable[[str, tuple[int, int]], bool],
) -> bool:
    """Map one Fara click to an approved host control on an unchanged frame.

    Bounds are half-open (left, top, right, bottom) in viewport coordinates.
    Run synchronously on the host UI thread. Hosts must invalidate the frame
    when content, focus, layout, navigation or available controls change.
    """
    if not _string(frame_id):
        raise ValueError("Expected a non-empty host frame ID")
    proposal = parse_fara15_action(
        output, screenshot_size=screenshot_size, viewport_size=viewport_size
    )
    if proposal["action"] != "left_click":
        raise ValueError("Only left_click can select a host control")
    x, y = proposal["coordinate"]
    selected = None
    for name, (bounds, handler) in targets.items():
        if not _string(name) or not callable(handler):
            raise ValueError("Expected named host callbacks")
        left, top, right, bottom = bounds
        if (
            any(type(n) is not int for n in bounds)
            or not 0 <= left < right <= viewport_size[0]
            or not 0 <= top < bottom <= viewport_size[1]
        ):
            raise ValueError("Expected an in-bounds host control")
        if left <= x < right and top <= y < bottom:
            if selected is not None:
                raise ValueError("Ambiguous host control")
            selected = (name, handler)
    if selected is None or current_frame() != frame_id:
        return False
    name, handler = selected
    if approve(name, (x, y)) is not True or current_frame() != frame_id:
        return False
    handler()
    return True
