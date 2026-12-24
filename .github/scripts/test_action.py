"""The Action's scripts, .github/action/: python3 -m unittest discover .github/scripts"""
import os
import pathlib
import subprocess
import tempfile
import unittest

ACTION = pathlib.Path(__file__).resolve().parent.parent / "action"
REFUSED_PULL_REQUEST = (
    "reef opens a pull request only in a job a push, a schedule or workflow_dispatch starts, "
    "which runs the repository's own code, and this job's event is {}"
)
PINNED = (ACTION / "lunarlight.sha").read_text().strip()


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

    def test_check_takes_each_locale_as_one_argument(self):
        self.assertEqual(
            self.arguments("pull_request", config="app/reef.toml", locales=" nl\n\npt-BR  $(touch x) "),
            [
                "check", "--config=app/reef.toml", "--locale=nl", "--locale=pt-BR",
                "--locale=$(touch", "--locale=x)", "--format=github",
            ],
        )
        self.assertFalse((self.folder / "x").exists())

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

    def test_translate_opens_a_pull_request_only_where_told_to(self):
        self.assertEqual(
            self.arguments(command="translate", pull_request="true"),
            ["translate", "--config=reef.toml", "--pull-request", "--branch=reef/translate"],
        )
        # Empty is false, as action.yml reads it when it hands over the token.
        for value in ("false", ""):
            self.assertEqual(
                self.arguments(command="translate", pull_request=value, branch="mine"),
                ["translate", "--config=reef.toml"],
            )

    def test_translate_takes_each_locale_as_one_argument(self):
        self.assertEqual(
            self.arguments(
                "schedule", command="translate", locales=" nl de\n\npt-BR *  ",
                engine="claude", level="3", pull_request="true", branch="i18n/$(touch x)",
            ),
            [
                "translate", "--config=reef.toml", "--locale=nl", "--locale=de", "--locale=pt-BR",
                "--locale=*", "--engine=claude", "--level=3", "--pull-request",
                "--branch=i18n/$(touch x)",
            ],
        )
        self.assertFalse((self.folder / "x").exists())

    def test_a_pull_request_is_opened_only_where_the_repository_runs_its_own_code(self):
        for event in ("push", "schedule", "workflow_dispatch"):
            self.assertIn("--pull-request", self.arguments(event, command="translate", pull_request="true"))
        for event in (
            "pull_request", "pull_request_target", "workflow_run", "issue_comment", "release",
            "repository_dispatch", "merge_group",
        ):
            self.refused(REFUSED_PULL_REQUEST.format(event), event, command="translate", pull_request="true")
        self.refused(REFUSED_PULL_REQUEST.format("not named"), "", command="translate", pull_request="true")

    def test_translate_into_the_working_tree_and_the_rest_run_in_any_job(self):
        for event in ("pull_request", "pull_request_target", ""):
            self.assertEqual(
                self.arguments(event, command="translate", pull_request="false"),
                ["translate", "--config=reef.toml"],
            )
            self.assertEqual(self.arguments(event)[0], "check")
            self.assertEqual(self.arguments(event, command="doctor")[0], "doctor")

    def test_lunarlight_is_taken_at_a_full_sha_alone(self):
        self.assertEqual(self.arguments(lunarlight_ref=PINNED)[0], "check")
        for ref in ("main", "v1.0.0", PINNED[:12], PINNED.upper(), PINNED + "0", " " + PINNED):
            self.refused("reef's lunarlight-ref input is a commit's full SHA, 40 hexadecimal digits", lunarlight_ref=ref)

    def test_an_input_another_command_takes_is_refused(self):
        self.refused("reef's layer input is doctor's alone", layer="actions")
        self.refused("reef's layer input is doctor's alone", command="translate", layer="actions")
        self.refused("reef's locales input is check's and translate's alone", command="doctor", locales="nl")
        for name in ("engine", "level"):
            for command in ("check", "doctor"):
                self.refused(
                    "reef's engine and level inputs are translate's alone",
                    command=command, **{name: "1"},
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
    """build.sh source: Lunarlight beside the Action at the pinned commit, and the build's key."""

    def setUp(self):
        super().setUp()
        self.action = self.folder / "actions" / "reef" / "v1"
        (self.action / "crates" / "reef-cli").mkdir(parents=True)
        (self.action / ".github" / "action").mkdir(parents=True)
        for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "crates/reef-cli/main.rs"):
            (self.action / name).write_text(name)
        self.cloned = self.folder / "actions" / "reef" / "lunarlight"
        self.upstream = self.folder / "upstream"
        self.git("init", "--quiet", "--initial-branch=main", str(self.upstream))
        self.git("-C", str(self.upstream), "config", "uploadpack.allowAnySHA1InWant", "true")
        self.commits = []
        for text in ("pinned", "newer"):
            (self.upstream / "Cargo.toml").write_text(f"# {text}\n")
            self.git("-C", str(self.upstream), "add", "Cargo.toml")
            self.git("-C", str(self.upstream), "commit", "--quiet", "-m", text)
            self.commits.append(self.git("-C", str(self.upstream), "rev-parse", "HEAD").strip())
        # The pin is not the newest commit, so that it is fetched by its SHA.
        self.pin(self.commits[0])

    def pin(self, commit: str):
        (self.action / ".github" / "action" / "lunarlight.sha").write_text(f"{commit}\n")

    def git(self, *arguments: str) -> str:
        identity = ["-c", "user.name=Reef", "-c", "user.email=reef@example.invalid", "-c", "commit.gpgsign=false"]
        return subprocess.run(["git", *identity, *arguments], check=True, capture_output=True, text=True).stdout

    def source(self, ref: str = "") -> subprocess.CompletedProcess:
        return self.script(
            "build.sh", "source", GITHUB_ACTION_PATH=str(self.action), RUNNER_OS="Linux", RUNNER_ARCH="X64",
            LUNARLIGHT_URL=f"file://{self.upstream}", LUNARLIGHT_REF=ref, HOME=str(self.folder),
            GIT_CONFIG_NOSYSTEM="1",
        )

    def key(self, commit: str, ref: str = "") -> str:
        done = self.source(ref)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn(f"Reef builds against Lunarlight at {commit}.", done.stdout)
        self.assertEqual(self.git("-C", str(self.cloned), "rev-parse", "HEAD").strip(), commit)
        self.assertEqual((self.cloned / "Cargo.toml").read_text(), "# pinned\n" if commit == self.commits[0] else "# newer\n")
        lines = self.output.read_text().splitlines()
        self.assertEqual(len(lines), 1)
        self.assertTrue(lines[0].startswith("key=reef-build-Linux-X64-"), lines[0])
        self.assertTrue(lines[0].endswith(f"-{commit}"), lines[0])
        return lines[0]

    def test_lunarlight_is_fetched_at_the_pinned_commit(self):
        first = self.key(self.commits[0])
        # A checkout at the commit is taken as it is, with nothing fetched.
        (self.upstream / ".git").rename(self.folder / "gone")
        self.assertEqual(self.key(self.commits[0]), first)

    def test_a_given_sha_and_a_new_pin_move_the_checkout_that_is_there(self):
        self.key(self.commits[0])
        self.key(self.commits[1], ref=self.commits[1])
        self.key(self.commits[0])
        self.pin(self.commits[1])
        self.key(self.commits[1])

    def test_lunarlight_is_taken_at_a_full_sha_alone(self):
        for ref in ("main", self.commits[0][:12]):
            done = self.source(ref)
            self.assertEqual(done.returncode, 1)
            self.assertIn(f"::error::Lunarlight is taken at a commit's full SHA, and {ref} is none", done.stdout)
            self.assertFalse(self.cloned.exists())
        self.pin("main")
        done = self.source()
        self.assertEqual(done.returncode, 1)
        self.assertIn("::error::Lunarlight is taken at a commit's full SHA, and main is none", done.stdout)

    def test_a_commit_lunarlight_does_not_have_stops_the_step(self):
        done = self.source("0" * 40)
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual(self.output.read_text(), "")

    def test_a_directory_that_is_no_checkout_is_left_as_it_is(self):
        self.cloned.mkdir()
        (self.cloned / "Cargo.toml").write_text("mine")
        done = self.source()
        self.assertEqual(done.returncode, 1)
        self.assertIn("is there, and is no git checkout to put Lunarlight in", done.stdout)
        self.assertEqual((self.cloned / "Cargo.toml").read_text(), "mine")

    def test_the_key_moves_with_every_source(self):
        first = self.key(self.commits[0])
        (self.action / "crates" / "reef-cli" / "main.rs").write_text("changed")
        self.assertNotEqual(self.key(self.commits[0]), first)

    def test_it_takes_only_source_or_build(self):
        done = self.script("build.sh", "run", GITHUB_ACTION_PATH=str(self.action))
        self.assertEqual(done.returncode, 1)
        self.assertIn("::error::build.sh takes source or build", done.stdout)


class Pin(unittest.TestCase):
    def test_the_pin_is_one_full_sha(self):
        self.assertRegex((ACTION / "lunarlight.sha").read_text(), r"\A[0-9a-f]{40}\n\Z")


if __name__ == "__main__":
    unittest.main()
