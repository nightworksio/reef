"""The Action's scripts, .github/action/: python3 -m unittest discover .github/scripts"""
import os
import pathlib
import subprocess
import tempfile
import unittest

ACTION = pathlib.Path(__file__).resolve().parent.parent / "action"
REFUSED_PULL_REQUEST = "reef opens no pull request in a job a {} event starts"


class Scripts(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.folder = pathlib.Path(self.directory.name)
        self.output = self.folder / "output"
        self.output.write_text("")

    def script(self, name: str, *arguments: str, **env: str) -> subprocess.CompletedProcess:
        self.output.write_text("")
        environment = {"PATH": os.environ["PATH"], "GITHUB_OUTPUT": str(self.output)}
        environment.update(env)
        return subprocess.run(
            ["bash", str(ACTION / name), *arguments],
            env=environment, capture_output=True, text=True, cwd=self.folder, check=False,
        )


class Run(Scripts):
    """run.sh: the inputs, refused or turned into reef's arguments."""

    def setUp(self):
        super().setUp()
        self.ran = self.folder / "ran"
        self.reef = self.folder / "reef"
        self.reef.write_text(f"#!/bin/sh\nfor a in \"$@\"; do printf '%s\\0' \"$a\"; done > '{self.ran}'\n")
        self.reef.chmod(0o755)

    def run_sh(self, mode: str, event: str, inputs: dict) -> subprocess.CompletedProcess:
        env = {"REEF": str(self.reef), "GITHUB_EVENT_NAME": event}
        env.update({name.upper().replace("-", "_"): value for name, value in inputs.items()})
        return self.script("run.sh", mode, **env)

    def arguments(self, event: str = "push", **inputs: str) -> list:
        self.ran.unlink(missing_ok=True)
        checked = self.run_sh("check", event, inputs)
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        self.assertEqual(self.output.read_text(), "")
        self.assertFalse(self.ran.exists())
        ran = self.run_sh("run", event, inputs)
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        return self.ran.read_text().split("\0")[:-1]

    def refused(self, said: str, event: str = "push", **inputs: str):
        self.ran.unlink(missing_ok=True)
        for mode in ("check", "run"):
            answered = self.run_sh(mode, event, inputs)
            self.assertEqual(answered.returncode, 1, mode)
            self.assertIn(f"::error::{said}", answered.stdout, mode)
            self.assertTrue(self.output.read_text().startswith(f"refused={said}"), mode)
            self.assertEqual(len(self.output.read_text().splitlines()), 1, mode)
            self.assertFalse(self.ran.exists(), mode)

    def test_without_a_command_it_checks_as_annotations(self):
        self.assertEqual(self.arguments(), ["check", "--config=reef.toml", "--format=github"])

    def test_doctor_holds_the_config_to_the_layer_it_is_given(self):
        self.assertEqual(
            self.arguments(command="doctor", config="app/reef.toml"),
            ["doctor", "--config=app/reef.toml", "--format=github"],
        )
        for layer in ("actions", "serverless", "container"):
            self.assertEqual(
                self.arguments("pull_request", command="doctor", layer=layer),
                ["doctor", "--config=reef.toml", f"--layer={layer}", "--format=github"],
            )

    def test_translate_opens_a_pull_request_unless_told_not_to(self):
        self.assertEqual(
            self.arguments(command="translate"),
            ["translate", "--config=reef.toml", "--pull-request", "--branch=reef/translate"],
        )
        self.assertEqual(
            self.arguments(command="translate", pull_request="false", branch="mine"),
            ["translate", "--config=reef.toml"],
        )

    def test_translate_takes_each_locale_as_one_argument(self):
        self.assertEqual(
            self.arguments(
                "schedule", command="translate", locales=" nl de\n\npt-BR *  ",
                engine="claude", level="3", branch="i18n/$(touch x)",
            ),
            [
                "translate", "--config=reef.toml", "--locale=nl", "--locale=de", "--locale=pt-BR",
                "--locale=*", "--engine=claude", "--level=3", "--pull-request",
                "--branch=i18n/$(touch x)",
            ],
        )
        self.assertFalse((self.folder / "x").exists())

    def test_translate_into_the_working_tree_runs_in_a_pull_requests_job(self):
        for event in ("pull_request", "pull_request_target"):
            self.assertEqual(
                self.arguments(event, command="translate", pull_request="false"),
                ["translate", "--config=reef.toml"],
            )
            self.refused(REFUSED_PULL_REQUEST.format(event), event, command="translate")

    def test_an_input_another_command_takes_is_refused(self):
        self.refused("reef's layer input is doctor's alone", layer="actions")
        self.refused("reef's layer input is doctor's alone", command="translate", layer="actions")
        for name in ("locales", "engine", "level"):
            self.refused("reef's locales, engine and level inputs are translate's alone", **{name: "1"})
            self.refused(
                "reef's locales, engine and level inputs are translate's alone",
                command="doctor", **{name: "1"},
            )

    def test_a_value_an_input_cannot_have_is_refused(self):
        self.refused("reef's command input is check, doctor or translate", command="publish")
        self.refused("reef's layer input is actions, serverless or container", command="doctor", layer="edge")
        self.refused("reef's level input is 0, 1, 2 or 3", command="translate", level="4")
        self.refused("reef's pull-request input is true or false", pull_request="yes")

    def test_it_takes_only_check_or_run(self):
        answered = self.script("run.sh", "build")
        self.assertEqual(answered.returncode, 1)
        self.assertIn("::error::run.sh takes check or run", answered.stdout)


class Path(Scripts):
    """path.sh: the binary on the job's PATH, and its outputs."""

    def setUp(self):
        super().setUp()
        self.path = self.folder / "path"
        self.path.write_text("")
        (self.folder / "bin").mkdir()
        self.reef = self.folder / "bin" / "reef"
        self.reef.write_text("#!/bin/sh\n[ \"$1\" = --version ] && echo 'reef 0.1.0'\n")
        self.reef.chmod(0o755)

    def ran(self) -> subprocess.CompletedProcess:
        return self.script("path.sh", REEF=str(self.reef), GITHUB_PATH=str(self.path))

    def test_the_binarys_directory_is_put_on_the_path_and_its_path_and_version_are_outputs(self):
        done = self.ran()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(self.path.read_text(), f"{self.folder / 'bin'}\n")
        self.assertEqual(self.output.read_text(), f"binary={self.reef}\nversion=0.1.0\n")

    def test_a_binary_that_does_not_run_stops_the_step(self):
        self.reef.write_text("#!/bin/sh\nexit 3\n")
        done = self.ran()
        self.assertEqual(done.returncode, 3)
        self.assertEqual(self.path.read_text(), "")
        self.assertEqual(self.output.read_text(), "")


class Build(Scripts):
    """build.sh source: Lunarlight beside the Action, and the build's key."""

    def setUp(self):
        super().setUp()
        self.action = self.folder / "actions" / "reef" / "v1"
        (self.action / "crates" / "reef-cli").mkdir(parents=True)
        for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "crates/reef-cli/main.rs"):
            (self.action / name).write_text(name)
        self.lunarlight = self.folder / "upstream"
        self.git("init", "--quiet", "--initial-branch=main", str(self.lunarlight))
        (self.lunarlight / "Cargo.toml").write_text("[workspace]\n")
        self.git("-C", str(self.lunarlight), "add", "Cargo.toml")
        self.git("-C", str(self.lunarlight), "commit", "--quiet", "-m", "lunarlight")
        self.commit = self.git("-C", str(self.lunarlight), "rev-parse", "HEAD").strip()

    def git(self, *arguments: str) -> str:
        identity = ["-c", "user.name=Reef", "-c", "user.email=reef@example.invalid", "-c", "commit.gpgsign=false"]
        return subprocess.run(["git", *identity, *arguments], check=True, capture_output=True, text=True).stdout

    def source(self) -> subprocess.CompletedProcess:
        return self.script(
            "build.sh", "source", GITHUB_ACTION_PATH=str(self.action), RUNNER_OS="Linux", RUNNER_ARCH="X64",
            LUNARLIGHT_URL=str(self.lunarlight), LUNARLIGHT_REF="main", HOME=str(self.folder),
        )

    def key(self) -> str:
        done = self.source()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn(f"Reef builds against Lunarlight at {self.commit}.", done.stdout)
        lines = self.output.read_text().splitlines()
        self.assertEqual(len(lines), 1)
        self.assertTrue(lines[0].startswith("key=reef-build-Linux-X64-"), lines[0])
        self.assertTrue(lines[0].endswith(f"-{self.commit}"), lines[0])
        return lines[0]

    def test_lunarlight_is_cloned_beside_the_action_where_it_is_not_there(self):
        first = self.key()
        cloned = self.folder / "actions" / "reef" / "lunarlight"
        self.assertEqual(self.git("-C", str(cloned), "rev-parse", "HEAD").strip(), self.commit)
        # A checkout that is there is taken as it is.
        (self.lunarlight / ".git").rename(self.folder / "gone")
        self.assertEqual(self.key(), first)

    def test_the_key_moves_with_every_source(self):
        first = self.key()
        (self.action / "crates" / "reef-cli" / "main.rs").write_text("changed")
        self.assertNotEqual(self.key(), first)

    def test_it_takes_only_source_or_build(self):
        done = self.script("build.sh", "run", GITHUB_ACTION_PATH=str(self.action))
        self.assertEqual(done.returncode, 1)
        self.assertIn("::error::build.sh takes source or build", done.stdout)


if __name__ == "__main__":
    unittest.main()
