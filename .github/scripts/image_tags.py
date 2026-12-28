"""The tags the image of a release takes.

`git ls-remote --tags origin | image_tags.py v0.2.1` prints its version, and
the minor and the major that move to it: each only where no release of that
line is higher, so that a patch of an old line takes nobody back. A
pre-release moves neither.
"""

import re
import sys

RELEASE = re.compile(r"v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)")
VERSION = re.compile(RELEASE.pattern + r"(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?")


def tags(tag: str, refs: list[str]) -> list[str]:
    """The tags of the release `tag`, among the releases that `refs` name."""
    if not VERSION.fullmatch(tag):
        raise ValueError(f"{tag} names no version")
    taken = [tag[1:]]
    if not RELEASE.fullmatch(tag):
        return taken
    names = (ref.strip().rpartition("refs/tags/")[2].removesuffix("^{}") for ref in refs)
    found = (RELEASE.fullmatch(name) for name in names)
    released = {tuple(map(int, match.groups())) for match in found if match}
    version = tuple(int(part) for part in tag[1:].split("."))
    for length in (2, 1):
        line = version[:length]
        if all(other <= version for other in released if other[:length] == line):
            taken.append(".".join(map(str, line)))
    return taken


if __name__ == "__main__":
    try:
        print("\n".join(tags(sys.argv[1], sys.stdin.readlines())))
    except (IndexError, ValueError) as error:
        sys.exit(f"image: {error}")
