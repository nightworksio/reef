"""pins.py's reading of the pins: python3 -m unittest discover .github/scripts"""
import unittest

import pins

SCRIPT = """case "$tool" in
  cargo-audit)
    version="0.22.2"
    url="https://github.com/rustsec/rustsec/releases/download/cargo-audit%2Fv${version}/cargo-audit.tgz"
    member="cargo-audit"
    ;;
  wasm-bindgen | wasm-bindgen-test-runner)
    version="0.2.130"
    url="https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${version}/wasm-bindgen.tar.gz"
    member="wasm-bindgen"
    ;;
  *)
    exit 2
    ;;
esac
"""

ELSEWHERE = """case "$tool" in
  helm)
    version="4.3.1"
    url="https://get.helm.sh/helm-v${version}-linux-amd64.tar.gz"
    member="linux-amd64/helm"
    ;;
esac
"""


class Tools(unittest.TestCase):
    def test_each_tool_is_read_with_its_repository_and_tag_shape(self):
        self.assertEqual(pins.tools(SCRIPT), [
            pins.Pin("cargo-audit", "0.22.2", "rustsec/rustsec", "cargo-audit/v{}"),
            pins.Pin("wasm-bindgen", "0.2.130", "wasm-bindgen/wasm-bindgen", "{}"),
        ])

    def test_a_tool_released_outside_github_is_refused(self):
        with self.assertRaises(ValueError):
            pins.tools(ELSEWHERE)

    def test_every_tool_the_install_script_pins_is_read(self):
        script = (pins.ROOT / ".github/scripts/install-tool.sh").read_text()
        usage = script.split("usage: install-tool.sh <")[1].split(">")[0].split("|")
        self.assertEqual(sorted(pin.name for pin in pins.tools(script)), sorted(usage))


class Newer(unittest.TestCase):
    PIN = pins.Pin("cargo-audit", "0.22.2", "rustsec/rustsec", "cargo-audit/v{}")

    def test_the_newest_tag_of_the_pin_s_shape_is_named(self):
        tags = ["rustsec/v0.31.0", "cargo-audit/v0.22.10", "cargo-audit/v0.22.9"]
        self.assertEqual(pins.newer(self.PIN, tags), "0.22.10")

    def test_nothing_is_named_where_the_pin_is_newest(self):
        self.assertIsNone(pins.newer(self.PIN, ["cargo-audit/v0.22.2", "cargo-audit/v0.9.0"]))
        self.assertIsNone(pins.newer(self.PIN, ["v1.0.0"]))


if __name__ == "__main__":
    unittest.main()
