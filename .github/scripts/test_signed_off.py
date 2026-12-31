"""signed-off.sh's judgement of commits: python3 -m unittest discover .github/scripts"""
import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).with_name("signed-off.sh")

WHO = {
    f"GIT_{role}_{what}": value
    for role in ("AUTHOR", "COMMITTER")
    for what, value in (("NAME", "Ada"), ("EMAIL", "ada@example.com"))
}


class SignedOff(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = pathlib.Path(folder.name)
        (self.root / ".github/scripts").mkdir(parents=True)
        shutil.copy(SCRIPT, self.root / ".github/scripts")
        self.git("init", "--quiet", "--initial-branch=main")
        self.commit("base", {"both.txt": "one\n"})
        self.git("branch", "base")
        self.git("switch", "--quiet", "--create", "work")

    def git(self, *arguments):
        # Nothing of the settings of whoever runs the tests: no key, no hook.
        env = {"PATH": os.environ["PATH"], "HOME": str(self.root),
               "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1", **WHO}
        return subprocess.run(["git", *arguments], cwd=self.root, env=env, check=True,
                              capture_output=True, text=True).stdout.strip()

    def commit(self, subject, files, signed=True):
        for name, text in files.items():
            (self.root / name).write_text(text)
        self.git("add", "--", *files)
        self.git("commit", "--quiet", "-m", subject, *(["--signoff"] if signed else []))

    def judged(self):
        ended = subprocess.run([self.root / ".github/scripts/signed-off.sh", "base"],
                               capture_output=True, text=True, check=False)
        return ended.returncode, ended.stdout

    def merged(self):
        """`work`, signed off, merged into a `main` that has moved on, as GitHub does it."""
        self.commit("work", {"work.txt": "work\n"})
        self.git("switch", "--quiet", "main")
        self.commit("meanwhile", {"main.txt": "main\n"})
        self.git("merge", "--quiet", "--no-ff", "-m", "Merge pull request #1", "work")

    def test_a_commit_signed_off_passes(self):
        self.commit("work", {"work.txt": "work\n"})
        self.assertEqual(self.judged(), (0, ""))

    def test_a_commit_not_signed_off_is_named(self):
        self.commit("work", {"work.txt": "work\n"}, signed=False)
        code, said = self.judged()
        self.assertEqual(code, 1)
        self.assertIn(" work has no `Signed-off-by", said)

    def test_a_merge_that_changes_nothing_itself_passes(self):
        self.merged()
        self.assertEqual(self.judged(), (0, ""))

    def test_a_merge_with_a_change_of_its_own_is_named(self):
        self.merged()
        (self.root / "slipped.txt").write_text("in\n")
        self.git("add", "slipped.txt")
        self.git("commit", "--quiet", "--amend", "--no-edit")
        code, said = self.judged()
        self.assertEqual(code, 1)
        self.assertIn("Merge pull request #1 has no", said)

    def test_a_merge_somebody_settled_is_named(self):
        self.commit("work", {"both.txt": "work\n"})
        self.git("switch", "--quiet", "main")
        self.commit("meanwhile", {"both.txt": "main\n"})
        with self.assertRaises(subprocess.CalledProcessError):
            self.git("merge", "--quiet", "--no-ff", "work")
        self.commit("settled", {"both.txt": "both\n"}, signed=False)
        code, said = self.judged()
        self.assertEqual(code, 1)
        self.assertIn(" settled has no", said)

    def test_a_merge_does_not_hide_a_commit_it_brings(self):
        self.commit("hidden", {"hidden.txt": "hidden\n"}, signed=False)
        self.merged()
        code, said = self.judged()
        self.assertEqual(code, 1)
        self.assertIn(" hidden has no", said)
        self.assertNotIn("Merge pull request", said)


if __name__ == "__main__":
    unittest.main()
