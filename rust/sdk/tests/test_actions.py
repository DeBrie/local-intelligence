"""Run with python3 rust/sdk/tests/test_actions.py, including before a native build."""

import importlib.util
import json
import unittest
from pathlib import Path

source = (
    Path(__file__).resolve().parents[1] / "python/local_intelligence_sdk/actions.py"
)
spec = importlib.util.spec_from_file_location("actions", source)
actions = importlib.util.module_from_spec(spec)
spec.loader.exec_module(actions)
parse = actions.parse_fara_action
parse15 = actions.parse_fara15_action


def call(action, **fields):
    return json.dumps(
        {"name": "computer_use", "arguments": {"action": action, **fields}}
    )


class ActionTest(unittest.TestCase):
    def test_tagged_call_scales_independently_and_discards_prefix(self):
        proposal = call("left_click", coordinate=[714, 448])
        output = f"Introductory text\n<tool_call>\n{proposal}\n</tool_call>\n"
        self.assertEqual(
            parse(output, viewport_size=(1200, 800)),
            {"action": "left_click", "coordinate": [600, 400]},
        )

    def test_pixel_bounds_and_custom_screenshot(self):
        for point, expected in [([0, 0], [0, 0]), ([19, 9], [6, 26])]:
            args = parse(
                call("mouse_move", coordinate=point),
                screenshot_size=(20, 10),
                viewport_size=(7, 29),
            )
            self.assertEqual(args["coordinate"], expected)
        args = parse(
            call("type", coordinate=[4, 8], text="café", press_enter=False),
            screenshot_size=(10, 10),
            viewport_size=(25, 5),
        )
        self.assertEqual(
            args,
            {
                "action": "type",
                "coordinate": [10, 4],
                "text": "café",
                "press_enter": False,
            },
        )

    def test_valid_bare_calls_preserve_fields_and_scroll_sign(self):
        for action, fields in [
            ("key", {"keys": ["Shift", "Tab"]}),
            ("type", {"coordinate": [0, 0], "text": "example"}),
            ("scroll", {"pixels": -400}),
            ("scroll", {"pixels": 250}),
            ("visit_url", {"url": "https://example.org/path?q=test"}),
            ("web_search", {"query": "lunar eclipse"}),
            ("history_back", {}),
            ("pause_and_memorize_fact", {"fact": "Wednesday"}),
            ("wait", {"time": 0.5}),
            ("terminate", {"status": "success"}),
            ("terminate", {"status": "failure"}),
        ]:
            with self.subTest(action=action):
                self.assertEqual(
                    parse(call(action, **fields)), dict(action=action, **fields)
                )

    def test_invalid_frames_and_duplicate_keys(self):
        bare = call("history_back")
        tagged = f"<tool_call>{bare}</tool_call>"
        for output in [
            None,
            "",
            "x" * 65537,
            "[[]]",
            "{}",
            "<tool_call>",
            tagged * 2,
            tagged + "more",
            bare + tagged,
            bare + bare,
            tagged[:-1],
            tagged.replace("<tool_call>", "<tool_call bad>"),
            bare.replace("computer_use", "another_tool"),
            bare.replace('"action"', '"action":"wait","action"'),
            bare.replace('"name"', '"name":"other","name"'),
            '{"name":"computer_use","arguments":[]}',
            '{"name":"computer_use","arguments":{},"extra":1}',
            '{"name":"computer_use","arguments":' + "[" * 2000 + "]" * 2000 + "}",
        ]:
            with self.subTest(output=str(output)[:64]), self.assertRaises(ValueError):
                parse(output)

    def test_invalid_coordinates_and_dimensions(self):
        for point in [
            False,
            [5],
            [1, 2, 3],
            [0, 896],
            [1428, 0],
            [0, -1],
            ["x", 2],
            [1.0, 3],
            [False, 0],
            [float("inf"), 0],
        ]:
            with self.subTest(point=point), self.assertRaises(ValueError):
                parse(call("left_click", coordinate=point))
        for field in ["screenshot_size", "viewport_size"]:
            for size in [(0, 2), (1, -1), (True, 10), (4, 1.1), (65537, 1), "", 5]:
                with self.subTest(size=size), self.assertRaises(ValueError):
                    parse(call("history_back"), **{field: size})

    def test_rejects_unsupported_actions_and_malformed_arguments(self):
        for output in [
            call("click", coordinate=[3, 4]),
            call("execute"),
            call([]),
            call("left_click"),
            call("history_back", text="unexpected"),
            call("type", text="missing point"),
            call("type", text=3, coordinate=[1, 1]),
            call("type", text="a", coordinate=[1, 1], press_enter=1),
            call("key", keys="Tab"),
            call("key", keys=[]),
            call("key", keys=["Tab", 1]),
            call("web_search", query=" "),
            call("web_search", query="\ud800"),
            call("pause_and_memorize_fact", fact=None),
            call("wait", time=-1),
            call("wait", time=float("nan")),
            call("wait", time=True),
            call("scroll", pixels=0),
            call("scroll", pixels=float("inf")),
            call("terminate", status="maybe"),
        ]:
            with self.subTest(output=output), self.assertRaises(ValueError):
                parse(output)
        for url in [
            "file:///tmp",
            "bad",
            "https://",
            "http://me@example.org",
            "https://example.org:99999",
            "https://example.org/a b",
        ]:
            with self.subTest(url=url), self.assertRaises(ValueError):
                parse(call("visit_url", url=url))


class Fara15Test(unittest.TestCase):
    def test_tagged_question(self):
        message = """<tool_call>
{"name":"computer_use","arguments":{"action":"ask_user_question","question":"Which city?"}}
</tool_call>"""
        self.assertEqual(
            parse15(message), {"action": "ask_user_question", "question": "Which city?"}
        )

    def test_browser_schema_and_version_separation(self):
        for action, fields in [
            ("type", {"text": "Paris"}),
            ("terminate", {"answer": "Paris is in France."}),
            ("ask_user_question", {"question": "Which city?"}),
            ("read_page_answer_question", {"question": "Is it open?"}),
            ("hscroll", {"pixels": -400}),
        ]:
            with self.subTest(action=action):
                output = call(action, **fields)
                self.assertEqual(parse15(output), {"action": action, **fields})
                with self.assertRaises(ValueError):
                    parse(output)
        for action in [
            "right_click",
            "double_click",
            "triple_click",
            "left_click_drag",
        ]:
            with self.subTest(action=action):
                output = call(action, coordinate=[720, 450])
                self.assertEqual(
                    parse15(output, viewport_size=(900, 600)),
                    {"action": action, "coordinate": [450, 300]},
                )
                with self.assertRaises(ValueError):
                    parse(output)
        edge = call("left_click", coordinate=[1439, 899])
        self.assertEqual(parse15(edge)["coordinate"], [1439, 899])
        with self.assertRaises(ValueError):
            parse(edge)

    def test_invalid_browser_arguments(self):
        for output in [
            call("terminate", status="success"),
            call("terminate", answer=""),
            call("type", text="London", coordinate=[0, 0]),
            call("type", text="London", press_enter=True),
            call("hscroll", pixels=False),
            call("ask_user_question", question=[]),
            call("read_page_answer_question", question=" "),
            call("left_click_drag", coordinate=[[0, 0], [1, 1]]),
            call("right_click", coordinate=[1440, 0]),
            call("left_click_drag", coordinate=[1, 1], start=[0, 0]),
        ]:
            with self.subTest(output=output), self.assertRaises(ValueError):
                parse15(output)


class ReviewedClickTest(unittest.TestCase):
    def setUp(self):
        self.events = []
        self.frame = "page-a"
        self.targets = {"Next": ((50, 25, 100, 50), lambda: self.events.append("next"))}

    def dispatch(self, output=None, approve=lambda *_: True):
        return actions.dispatch_reviewed_click(
            output or call("left_click", coordinate=[720, 450]),
            screenshot_size=(1440, 900),
            viewport_size=(100, 50),
            targets=self.targets,
            frame_id="page-a",
            current_frame=lambda: self.frame,
            approve=approve,
        )

    def test_scales_and_invokes_only_the_reviewed_callback(self):
        def approve(name, point):
            self.events.append((name, point))
            self.targets.clear()
            return True

        self.assertTrue(self.dispatch(approve=approve))
        self.assertEqual(self.events, [("Next", (50, 25)), "next"])

    def test_denial_and_changed_frame_do_not_run_callbacks(self):
        for result in [False, None, 1, "yes"]:
            self.assertFalse(self.dispatch(approve=lambda *_: result))

        def navigate(*_):
            self.frame = "page-b"
            return True

        self.assertFalse(self.dispatch(approve=navigate))
        self.assertFalse(self.dispatch(approve=lambda *_: self.fail()))
        self.assertEqual(self.events, [])

    def test_outside_or_ambiguous_points_never_reach_approval(self):
        self.assertFalse(self.dispatch(call("left_click", coordinate=[719, 450]),
                                       approve=lambda *_: self.fail()))
        for bounds in [(20, 10, 52, 30), (0, 0, 101, 2), (1, 1, 1, 1)]:
            self.targets["Other"] = (bounds, lambda: self.fail())
            with self.assertRaises(ValueError):
                self.dispatch(approve=lambda *_: self.fail())
        self.assertEqual(self.events, [])

    def test_rejects_non_click_actions(self):
        for output in [call("type", text="go"), call("key", keys=["Enter"]),
                       call("visit_url", url="https://example.org")]:
            with self.assertRaises(ValueError):
                self.dispatch(output, approve=lambda *_: self.fail())
        self.assertEqual(self.events, [])


if __name__ == "__main__":
    unittest.main()
