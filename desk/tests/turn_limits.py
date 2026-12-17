"""Offline turn-limit and repeated-action tests for Freefall on Windows."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import types
import unittest


HERE = Path(__file__).resolve()
REQUEST = dict(mode="background", app="FixtureApp", pid=123, task="模拟窗口",
               consent=dict(provider="deepseek", region="", model="deepseek-flash"))
DONE = 'say "complete"\ndone "ok"\n'
CASES = {
    "default": ("wait 10\n---\n" * 7 + DONE, 30, 120),
    "limit": ("wait 10\n---\n" * 2 + DONE, 2, 120),
    "repeated": ('type "same"\n', 30, 120),
    "maximum": (DONE, 999, 120),
    "minimum": (DONE, 1, 120),
    "analysis": (DONE, 2, 60),
}


def module(name, filename):
    source = HERE.parent.parent / "src" / filename
    mod = sys.modules[name] = types.ModuleType(name)
    exec(compile(source.read_text(encoding="utf-8"), str(source), "exec"), vars(mod))
    return mod


def worker(case):
    script, turns, seconds = CASES[case]
    sys.modules["desk_keys"] = types.SimpleNamespace(read_key=lambda *_: "OFFLINE_ONLY")
    module("desk_approval", "approval.py")
    session = module("session", "session.py")
    session.first_visible_pid = lambda _: 123
    launch = session.launch

    def simulated_launch(args, env, folder, capture=False):
        if capture:
            if (args[0] != str(session.CLIENT) or args[args.index("--private") + 1] != "FixtureApp"
                    or not args[args.index("--brain") + 1].startswith("ws://127.0.0.1:")):
                raise RuntimeError("Unexpected client invocation")
            args.insert(1, "--fake")
            assert args[args.index("--seconds") + 1] == str(seconds)
        else:
            if ("freefall.cli" not in args or args[args.index("--host") + 1] != "127.0.0.1"
                    or env.pop("DEEPSEEK_API_KEY") != "OFFLINE_ONLY"):
                raise RuntimeError("Unexpected brain invocation")
            assert env["FREEFALL_MAX_TURNS"] == str(turns)
            assert env["FREEFALL_MAX_SECONDS"] == str(seconds)
            args[args.index("--provider") + 1] = "fake:scripted"
            path = Path(folder) / "fixture.txt"
            path.write_text(script, encoding="utf-8")
            env["FREEFALL_FAKE_SCRIPT_FILE"] = str(path)
        return launch(args, env, folder, capture)

    session.launch = simulated_launch
    session.main()


class TurnLimits(unittest.TestCase):
    def exercise(self, case, **fields):
        with tempfile.TemporaryDirectory() as folder:
            env = {n: os.environ[n] for n in ("SystemRoot", "WINDIR") if n in os.environ}
            env.update(HOME=folder, USERPROFILE=folder, TMP=folder, TEMP=folder)
            command = [sys.executable, "-I", "-B", "-X", "utf8", str(HERE), "--worker", case]
            with subprocess.Popen(command, cwd=folder, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  creationflags=subprocess.CREATE_NO_WINDOW) as child:
                # Keep stdin open, as the real launcher does until the task finishes.
                child.stdin.write(json.dumps(dict(REQUEST, **fields)).encode() + b"\n")
                child.stdin.flush()
                try:
                    self.assertEqual(child.wait(timeout=25), 0)
                except subprocess.TimeoutExpired:
                    child.stdin.write(b"stop\n")
                    child.stdin.flush()
                    raise
                events = [json.loads(line) for line in child.stdout]
                self.assertTrue(events)
                self.assertTrue(all(e["kind"] == "progress" for e in events[:-1]), events)
                return events[-1]

    def test_default_finishes_after_eight_turns(self):
        result = self.exercise("default")
        self.assertEqual(result["kind"], "done", result)
        self.assertIn("complete", result["text"])

    def test_two_turn_limit(self):
        result = self.exercise("limit", max_turns=2)
        self.assertEqual(result["kind"], "error", result)
        self.assertIn("2 轮", result["text"])
        self.assertNotIn("重复", result["text"])

    def test_repeated_action_is_not_a_safety_block(self):
        result = self.exercise("repeated")
        self.assertEqual(result["kind"], "error", result)
        self.assertIn("重复", result["text"])
        self.assertNotIn("禁止", result["text"])

    def test_boundaries(self):
        for case, turns in (("minimum", 1), ("maximum", 999)):
            with self.subTest(turns=turns):
                result = self.exercise(case, max_turns=turns)
                self.assertEqual(result["kind"], "done", result)

    def test_analysis_keeps_its_own_limits(self):
        result = self.exercise("analysis", mode="dry-run", max_turns=999)
        self.assertEqual(result["kind"], "done", result)

    def test_timeout_is_distinct_from_network_failure(self):
        session = module("session", "session.py")
        for message in (b"timed out before the task ended", b"task abc timeout: deadline"):
            self.assertIn("120 秒", session.explain_error(message, "Fake"))
            self.assertIn("60 秒", session.explain_error(message, "Fake", "dry-run"))
        self.assertIn("网络", session.explain_error(b"ConnectTimeout", "Fake"))

    def test_invalid_limits(self):
        session = module("session", "session.py")
        for value in (0, -1, 1000, 2.5, True, False, "20"):
            with self.subTest(value=value), self.assertRaises(session.Problem):
                session.parse(json.dumps(dict(REQUEST, max_turns=value)).encode())


if __name__ == "__main__":
    if sys.argv[1:2] == ["--worker"]:
        worker(sys.argv[2])
    else:
        unittest.main(verbosity=2)
