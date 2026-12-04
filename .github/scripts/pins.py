"""Names every hand pin with a newer release: the tools install-tool.sh
installs, which Dependabot does not move. A tool's release counts once it is a
week old, the cooldown dependabot.yml gives every ecosystem. It exits 1 while
any pin is behind."""
import pathlib
import re
import subprocess
import sys
import urllib.parse
from typing import NamedTuple

ROOT = pathlib.Path(__file__).resolve().parents[2]
NUMBER = r"(\d+(?:\.\d+)+)"
COOLDOWN_SECONDS = 7 * 24 * 60 * 60


class Pin(NamedTuple):
    name: str
    version: str
    repository: str
    shape: str


def tools(script: str) -> list[Pin]:
    """Each tool's pinned version, the repository it is released from, and the
    shape of that repository's tags, `{}` standing for the version. A tool
    released anywhere but GitHub has no releases to list here, and is refused
    rather than passed over."""
    pins: dict[tuple[str, str], Pin] = {}
    for block in re.finditer(r"^ {2}([\w| -]+)\)\n(.*?)\n {4};;", script, re.M | re.S):
        version = re.search(r'version="([^"]+)"', block.group(2))
        url = re.search(r'url="([^"]+)"', block.group(2))
        if not (version and url):
            continue
        name = block.group(1).split("|")[0].strip()
        parsed = urllib.parse.urlparse(url.group(1))
        if parsed.netloc != "github.com":
            raise ValueError(f"{name} is released from {parsed.netloc}, which pins.py cannot ask")
        parts = parsed.path.split("/")
        repository = "/".join(parts[1:3])
        shape = urllib.parse.unquote(parts[5]).replace("${version}", "{}")
        pins.setdefault((repository, shape), Pin(name, version.group(1), repository, shape))
    return list(pins.values())


def numbers(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in version.split("."))


def newer(pin: Pin, tags: list[str]) -> str | None:
    """The newest version among `tags` of the pin's shape, where it is newer."""
    shaped = re.compile(re.escape(pin.shape).replace(re.escape("{}"), NUMBER))
    versions = [match.group(1) for tag in tags if (match := shaped.fullmatch(tag))]
    newest = max(versions, key=numbers, default=pin.version)
    return newest if numbers(newest) > numbers(pin.version) else None


def run(*command: str) -> str:
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


def behind() -> list[str]:
    found = []
    for pin in tools((ROOT / ".github/scripts/install-tool.sh").read_text()):
        tags = run("gh", "api", f"repos/{pin.repository}/releases?per_page=100", "--jq",
                   ".[] | select(.draft or .prerelease | not)"
                   f" | select((.published_at | fromdateiso8601) < now - {COOLDOWN_SECONDS})"
                   " | .tag_name").split()
        if version := newer(pin, tags):
            found.append(f"{pin.name} {pin.version} has {version}")
    return found


if __name__ == "__main__":
    lines = behind()
    print("\n".join(lines) if lines else "Every hand pin is current.")
    sys.exit(1 if lines else 0)
