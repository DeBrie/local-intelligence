import unittest

from notes import previous_tag


def refs(*tags):
    return [f"abc\trefs/tags/{tag}" for tag in tags]


class ReleaseNotesTests(unittest.TestCase):
    def test_standalone_and_react_native_use_their_own_previous_tag(self):
        remote = refs("0.2.0", "v0.4.0", "0.2.1", "v0.2.0")
        self.assertEqual(previous_tag("sdk", "0.2.1", remote), "0.2.0")
        self.assertEqual(previous_tag("rn", "0.4.0", remote), "v0.2.0")

    def test_numerical_order_excludes_current_future_and_invalid_tags(self):
        remote = refs("0.9.9", "0.10.0", "1.0.0", "1.1.0", "v0.99.0",
                      "0.99.0-rc.1", "0.99.0^{}", "0.099.0", "misc")
        self.assertEqual(previous_tag("sdk", "1.0.0", remote), "0.10.0")

    def test_no_earlier_tag_for_this_train(self):
        remote = refs("v2.0.0", "v1.0.0", "1.0.0", "release-test")
        self.assertIsNone(previous_tag("sdk", "1.0.0", remote))
        self.assertIsNone(previous_tag("rn", "1.0.0", remote))

    def test_ignores_non_tag_refs_and_empty_input(self):
        self.assertIsNone(previous_tag("sdk", "1.0.0", ["", "abc refs/heads/0.2.0"]))
        self.assertIsNone(previous_tag("rn", "1.0.0", []))


if __name__ == "__main__":
    unittest.main()
