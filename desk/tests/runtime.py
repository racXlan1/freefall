"""Offline checks for the Desk worker with the bundled Freefall Python."""

import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock


SOURCE = Path(__file__).resolve().parents[1] / "src" / "session.py"
spec = importlib.util.spec_from_file_location("desk_session", SOURCE)
session = importlib.util.module_from_spec(spec)
spec.loader.exec_module(session)

RECIPIENT = dict(provider="qwen", region="intl", model="qwen-test")
WINDOW = dict(app="FixtureApp", pid=123, task="模拟窗口", **RECIPIENT)


def parse(**fields):
    return session.parse(json.dumps(fields).encode("utf-8"))


class Runtime(unittest.TestCase):
    def test_sharing_requires_the_selected_recipient(self):
        for mode in ("background", "dry-run"):
            request = dict(WINDOW, mode=mode)
            with self.subTest(mode=mode):
                self.assertEqual(parse(**request, consent=RECIPIENT)[:3], (mode, "FixtureApp", 123))
                with self.assertRaises(session.Problem):
                    parse(**request)
            for consent in (True, None, {}, dict(RECIPIENT, provider="openai"),
                            dict(RECIPIENT, region="cn"), dict(RECIPIENT, model="other-model")):
                with self.subTest(mode=mode, consent=consent), self.assertRaises(session.Problem):
                    parse(**request, consent=consent)

    def test_automatic_step_approval_does_not_grant_sharing(self):
        with self.assertRaises(session.Problem):
            parse(**WINDOW, mode="background", auto_approve=True)

    def test_simulated_connection_test_needs_no_sharing_consent(self):
        self.assertEqual(parse(mode="test", **RECIPIENT)[:3], ("test", "", 0))

    def test_multiline_answer_excludes_client_diagnostics(self):
        reply = "say: 第一行\r\nlog: 模型引用的文字\r\n第二行\r\nsay: 第三行\r\n"
        trailers = (
            "",
            "log: no frame: NoTargetWindow (x2)\r\n",
            "cmd1: Background keyboard/text input refused. Check that the target window is still open "
            "and the intended field is selected.\r\nlog: release failed: fixture\r\n",
            "released: fixture\r\ncmd2: Background pointer input refused. Check that the requested point "
            "is inside the target window and unobstructed.\r\n",
        )
        for trailer in trailers:
            with self.subTest(trailer=trailer):
                out = ("session fixture\r\n" + reply + trailer).encode("utf-8")
                answer = session.result("background", 0, out, b"", "Fake")
                self.assertEqual(answer, "第一行\nlog: 模型引用的文字\n第二行\n第三行")

    def test_client_log_identifies_the_turn_limit(self):
        out = b"session fixture\nlog: brain error max_turns: fixture-internal-detail\n"
        with self.assertRaisesRegex(session.Problem, "17 轮") as result:
            session.result("background", 1, out, b"error: task stopped\n", "Fake", turns=17)
        self.assertNotIn("fixture-internal-detail", str(result.exception))

    def test_background_uses_the_shared_freefall_lock(self):
        if importlib.util.find_spec("freefall.safety.acting") is None:
            self.skipTest("Freefall v0.2 has no acting lock")
        from freefall.safety import acting

        with tempfile.TemporaryDirectory() as folder, mock.patch.dict(os.environ, HOME=folder, USERPROFILE=folder):
            self.assertEqual(acting.lock_path(), Path(folder) / ".freefall" / "acting.lock")
            with session.action_guard("background"):
                with self.assertRaises(acting.AgentActing), acting.acting():
                    self.fail("Desk did not hold Freefall's lock")
                with self.assertRaises(session.Problem), session.action_guard("background"):
                    self.fail("a second Desk action was allowed")
                with session.action_guard("dry-run"):
                    pass
            with acting.acting():
                with self.assertRaises(session.Problem), session.action_guard("background"):
                    self.fail("Desk ignored another Freefall action")
            with session.action_guard("dry-run"), session.action_guard("background"):
                pass
            # An invalid lock path must stop the action rather than silently proceeding.
            blocked = Path(folder) / "file"
            blocked.touch()
            with mock.patch.object(acting, "lock_path", return_value=blocked / "acting.lock"):
                with self.assertRaises(session.Problem), session.action_guard("background"):
                    self.fail("Desk proceeded without an available lock")


if __name__ == "__main__":
    unittest.main(verbosity=2)
