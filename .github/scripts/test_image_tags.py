import unittest

from image_tags import tags


def refs(*names):
    return [f"0123abcd\trefs/tags/{name}\n" for name in names]


class Tags(unittest.TestCase):
    def test_the_highest_release_moves_its_lines(self):
        there = refs("v0.9.0", "v0.10.0", "v0.10.0^{}", "v0.10.1")
        self.assertEqual(tags("v0.10.1", there), ["0.10.1", "0.10", "0"])
        self.assertEqual(tags("v0.1.0", []), ["0.1.0", "0.1", "0"])

    def test_a_patch_of_an_old_line_takes_nobody_back(self):
        there = refs("v0.1.5", "v0.2.0", "v1.0.0")
        self.assertEqual(tags("v0.1.5", there), ["0.1.5", "0.1"])
        self.assertEqual(tags("v0.2.0", there), ["0.2.0", "0.2", "0"])
        # One that is published again after a later one.
        self.assertEqual(tags("v0.1.4", there), ["0.1.4"])

    def test_a_pre_release_moves_nothing_and_holds_nothing_back(self):
        there = refs("v0.2.0-rc.1", "v0.1.0", "other")
        self.assertEqual(tags("v0.2.0-rc.1", there), ["0.2.0-rc.1"])
        self.assertEqual(tags("v0.1.0", there), ["0.1.0", "0.1", "0"])

    def test_what_names_no_version_is_refused(self):
        for tag in ["0.1.0", "v0.1", "v0.1.0;x", "v0.1.0-", "v01.0.0", "v0.1.0\n"]:
            with self.assertRaises(ValueError):
                tags(tag, [])


if __name__ == "__main__":
    unittest.main()
