# Parse Fara-7B and Fara 1.5 computer-use proposals in Python

Each parser in `local_intelligence_sdk.actions` validates one proposed action and returns its arguments as a dictionary. The module runs locally with the Python standard library. It never loads a model, takes screenshots, opens URLs, presses keys or executes commands. Treat the returned data as untrusted, even when the model reports success.

## Fara-7B

The action names, fields and default screenshot dimensions follow the [Microsoft Fara-7B model card, section 2.4](https://huggingface.co/microsoft/Fara-7B#24-input-formats).

```python
from local_intelligence_sdk.actions import parse_fara_action

output = """<tool_call>
{"name":"computer_use","arguments":{"action":"left_click","coordinate":[714,448]}}
</tool_call>"""
proposal = parse_fara_action(output, viewport_size=(1200, 800))
assert proposal == {"action": "left_click", "coordinate": [600, 400]}
```

Pass a final `<tool_call>` block or just its JSON object if your client removed the tags. Introductory text before the tag is discarded. Missing or extra fields, duplicate JSON keys, multiple calls, trailing text, unknown actions and responses longer than 65,536 characters raise `ValueError`.

## Fara 1.5

Use `parse_fara15_action` for the [Fara 1.5 browser tool](https://huggingface.co/microsoft/Fara1.5-4B#tool-schema). Both versions use the same JSON envelope, so select the parser by model version. The 1.5 parser validates all 18 actions in [Microsoft’s browser schema](https://github.com/microsoft/fara/blob/main/src/fara/agents/fara/_prompts.py), including the page question action.

```python
from local_intelligence_sdk.actions import parse_fara15_action

output = """<tool_call>
{"name":"computer_use","arguments":{"action":"ask_user_question","question":"Which city?"}}
</tool_call>"""
assert parse_fara15_action(output) == {
    "action": "ask_user_question",
    "question": "Which city?",
}
```

The following fields replace or extend the Fara-7B arguments below.

| Fara 1.5 action | Fields besides `action` |
| --- | --- |
| `type` | `text` only |
| `terminate` | `answer` as a nonempty string |
| `right_click`, `double_click`, `triple_click` | `coordinate` as `[x, y]` |
| `left_click_drag` | One destination `coordinate` as `[x, y]` |
| `hscroll` | Nonzero `pixels` |
| `ask_user_question`, `read_page_answer_question` | `question` as a nonempty string |

## Coordinates

Set `screenshot_size=(width, height)` to the coordinate grid in the model prompt, including any resizing. Defaults are `(1428, 896)` for Fara-7B and `(1440, 900)` for Fara 1.5. For a fixed grid of 1,000 units on each axis, pass `screenshot_size=(1000, 1000)`. Both sizes accept integer dimensions from 1 to 65,536. Coordinates must be zero-based integer pixels inside that grid. When you supply `viewport_size`, the parser scales each axis independently using `pixel * viewport_extent // screenshot_extent`. The image must span the full viewport. Crop offsets and letterboxing require separate handling. Scroll distances stay unchanged.

## Fara-7B arguments

Every proposal requires `action`. The parser applies the following additional checks.

| Action | Other fields |
| --- | --- |
| `left_click`, `mouse_move` | `coordinate` as `[x, y]` |
| `type` | `coordinate` and `text`, with optional boolean `press_enter` |
| `key` | `keys` as a nonempty list of names |
| `scroll` | Nonzero `pixels`, positive for up and negative for down |
| `visit_url` | Absolute HTTP(S) `url` with a host and no credentials |
| `web_search` | `query` |
| `history_back` | None |
| `pause_and_memorize_fact` | `fact` |
| `wait` | Positive `time` in seconds |
| `terminate` | `status` of `success` or `failure` |

String arguments must contain non-whitespace text. Scroll and wait values must be finite numbers with magnitude at most `2**53 - 1`. URL checks are syntactic and make no network requests.

Run `python3 rust/sdk/tests/test_actions.py` from the repository root to test the parser without a native build.

## Connect a proposal to a reviewed app control

Use `dispatch_reviewed_click` with a screenshot of your own app. Supply only controls the user can safely select. The helper maps a Fara-7B or 1.5 left click to a single registered callback. It never clicks through to the operating system. All other action types are rejected.

```python
from local_intelligence_sdk.actions import dispatch_reviewed_click

pages = [1]
frame = lambda: f"page-{pages[-1]}"
proposal = '{"name":"computer_use","arguments":{"action":"left_click","coordinate":[720,450]}}'
ran = dispatch_reviewed_click(
    proposal,
    screenshot_size=(1440, 900),
    viewport_size=(100, 50),
    targets={"Next page": ((50, 25, 100, 50), lambda: pages.append(pages[-1] + 1))},
    frame_id="page-1",
    current_frame=frame,
    approve=lambda name, point: input(f"Allow {name} at {point}? [y/N] ") == "y",
)
```

Bounds include the left and top edges and exclude the right and bottom. Run on the UI thread, supply a fresh frame ID for every capture and invalidate it whenever content, focus or layout changes. The example uses monotonically increasing pages. Use a unique revision in a navigable app. The helper checks the frame before and after the callback that asks for approval. Only literal `True` authorizes the captured host handler. An unregistered point, stale frame or refusal returns `False`. Overlapping matches or invalid proposals raise `ValueError`. Handler exceptions propagate without retry.
