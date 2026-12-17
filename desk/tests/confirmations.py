"""Offline approval tests using Freefall's simulated Windows client.

Run from the source directory with Freefall's Python. Add --timeout to also
wait through a real unanswered confirmation. No desktop or provider is used.
"""

import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest


HERE = Path(__file__).resolve()
# The fixture screen is static. On 0.3 a mutating last step with no visible
# change cannot report success in the same turn. Inspect on the next turn.
SCRIPT = 'type "first"\npress return\n---\nsay "complete"\ndone "ok"\n'


def simulated_worker():
    source = HERE.parent.parent / "src" / "session.py"
    worker = types.ModuleType("session")
    sys.modules[worker.__name__] = worker
    sys.modules["desk_keys"] = types.SimpleNamespace(read_key=lambda *_: "OFFLINE_ONLY")
    approval = sys.modules["desk_approval"] = types.ModuleType("desk_approval")
    module = source.with_name("approval.py")
    exec(compile(module.read_text(encoding="utf-8"), str(module), "exec"), vars(approval))
    exec(compile(source.read_text(encoding="utf-8"), str(source), "exec"), vars(worker))
    worker.first_visible_pid = lambda _: 123
    launch = worker.launch

    def simulated_launch(args, env, folder, capture=False):
        if capture:
            if (args[0] != str(worker.CLIENT) or args[args.index("--private") + 1] != "FixtureApp"
                    or not args[args.index("--brain") + 1].startswith("ws://127.0.0.1:")):
                raise RuntimeError("Unexpected client invocation")
            args.insert(1, "--fake")
        else:
            if ("freefall.cli" not in args or args[args.index("--host") + 1] != "127.0.0.1"
                    or env.pop("DEEPSEEK_API_KEY") != "OFFLINE_ONLY"):
                raise RuntimeError("Unexpected brain invocation")
            args[args.index("--provider") + 1] = "fake:scripted"
            script = Path(folder) / "fixture.txt"
            # "sudo" alone is an inert text fixture that still triggers a hard block.
            script.write_text('type "sudo"\n' if "--hard-deny" in sys.argv else SCRIPT, encoding="utf-8")
            env["FREEFALL_FAKE_SCRIPT_FILE"] = str(script)
        child = launch(args, env, folder, capture)
        if capture:
            communicate = child.communicate

            def checked_communicate(*a, **kw):
                out, err = communicate(*a, **kw)
                # Retain only the count of commands executed by the fake client.
                Path("count").write_text(str(out.count(b" ok=true")), encoding="ascii")
                return out, err

            child.communicate = checked_communicate
        return child

    worker.launch = simulated_launch
    worker.main()


def read_events(pipe, events):
    for line in pipe:
        events.put(json.loads(line))
    events.put(None)


def send(pipe, message):
    data = message if isinstance(message, str) else json.dumps(message)
    pipe.write(data.encode("utf-8") + b"\n")
    pipe.flush()


class Confirmations(unittest.TestCase):
    def exercise(self, action, auto=None):
        request = dict(mode="background", task="模拟发送", app="FixtureApp", pid=123,
                       consent=dict(provider="deepseek", region="", model="deepseek-flash"))
        if auto is not None:
            request["auto_approve"] = auto
        with tempfile.TemporaryDirectory() as tmp:
            env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR") if k in os.environ}
            env.update(HOME=tmp, USERPROFILE=tmp, TMP=tmp, TEMP=tmp)
            command = [sys.executable, "-I", "-B", "-X", "utf8", str(HERE), "--worker"]
            if action == "hard-deny":
                command.append("--hard-deny")
            with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env,
                                  cwd=tmp, creationflags=subprocess.CREATE_NO_WINDOW) as child:
                events = queue.Queue()
                reader = threading.Thread(target=read_events, args=(child.stdout, events), daemon=True)
                reader.start()
                try:
                    send(child.stdin, request)
                    prompts = []
                    while True:
                        result = events.get(timeout=75 if action == "timeout" else 15)
                        self.assertIsNotNone(result, "Worker exited without a result")
                        if result["kind"] == "progress":
                            continue
                        if result["kind"] != "confirm":
                            break
                        self.assertIsNot(auto, True, "Auto-approval must not prompt")
                        ident = result["id"]
                        self.assertTrue(isinstance(ident, str) and ident)
                        self.assertNotIn(ident, prompts)
                        self.assertLess(len(prompts), 2)
                        self.assertIn(("first", "return")[len(prompts)], result["text"])
                        self.assertTrue(0 < result["seconds"] <= 60)
                        prompts.append(ident)
                        if action == "stop":
                            send(child.stdin, "stop")
                        elif action == "timeout":
                            started = time.monotonic()
                            countdown = result["seconds"]
                        else:
                            answer = dict(kind="confirm.reply", id=ident, approved=action == "allow")
                            if action == "allow":
                                # A stale denial may not reject the current step.
                                stale = prompts[-2] if len(prompts) > 1 else "0" * 32
                                send(child.stdin, dict(answer, id=stale, approved=False))
                                if len(prompts) == 1:
                                    time.sleep(2.4)  # Simulate reading the prompt before approving it.
                            elif action == "deny":
                                # Neither a truthy string nor an unrelated request ID may approve.
                                send(child.stdin, dict(answer, approved="true"))
                                send(child.stdin, dict(answer, id="unknown", approved=True))
                            send(child.stdin, answer)
                    self.assertEqual(child.wait(timeout=4), 0)
                    self.assertIsNone(events.get(timeout=2))
                finally:
                    if child.poll() is None:
                        try:
                            send(child.stdin, "stop")
                            child.wait(timeout=4)
                        except (OSError, subprocess.TimeoutExpired):
                            child.kill()
            count_path = Path(tmp) / "count"
            count = int(count_path.read_text(encoding="ascii")) if count_path.exists() else None
            self.assertEqual(len(prompts), 0 if auto is True else (2 if action == "allow" else 1), result)
            if action == "allow":
                self.assertEqual(result["kind"], "done", result)
                self.assertIn("complete", result["text"])
                self.assertEqual(count, 4)
            else:
                self.assertIn(result["kind"], ("error", "stopped"), result)
                self.assertIn(count, (0, None))
                if action == "stop":
                    self.assertEqual(result["kind"], "stopped")
                if action == "timeout":
                    self.assertGreaterEqual(time.monotonic() - started, countdown - 1)
                if action == "hard-deny":
                    self.assertIn("禁止", result["text"])
                    self.assertEqual(count, 0)

    def test_allow_each_step_and_ignore_stale_answers(self):
        self.exercise("allow", auto=False)

    def test_auto_approve_then_default_again(self):
        self.exercise("allow", auto=True)
        self.exercise("deny")

    def test_stop_while_waiting(self):
        self.exercise("stop")

    def test_auto_approve_respects_hard_blocks(self):
        self.exercise("hard-deny", auto=True)

    @unittest.skipUnless("--timeout" in sys.argv, "Add --timeout for the countdown test")
    def test_unanswered(self):
        self.exercise("timeout")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--worker"]:
        simulated_worker()
    else:
        unittest.main(argv=[arg for arg in sys.argv if arg != "--timeout"], verbosity=2)
