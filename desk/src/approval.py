"""One local, single-use relay for Freefall's interactive confirmation events.

The stock Windows terminal client answers every confirm.request with false.
Desk is the UI for those requests. Frames and commands pass unchanged.
Only the child process's inherited stdin carries decisions from the Desk UI.
"""
import asyncio
import json
import secrets
import threading
import time

from websockets.asyncio.client import connect
from websockets.asyncio.server import serve
from websockets.exceptions import ConnectionClosed


class ApprovalRelay:
    def __init__(self, upstream, app, task, auto, stop, notify, budget):
        self.upstream = upstream
        self.app = app
        self.auto = auto is True
        self.stop = stop
        self.notify = notify
        self.deadline = time.monotonic() + budget
        self.path = "/v1/session"
        self.token = secrets.token_hex(24)
        self.task = task
        self.started = False
        self.ready = threading.Event()
        self.closed = threading.Event()
        self.thread = threading.Thread(target=self._worker, daemon=True)
        self.lock = threading.Lock()
        self.pending = self.decision = None
        self.url = self.failure = None
        self.stop_code = None
        self.used = False
        self.answered = set()

    def reply(self, message):
        # An old, repeated or malformed answer must never approve a later command.
        with self.lock:
            if (self.pending and isinstance(message, dict)
                    and message.get("kind") == "confirm.reply"
                    and message.get("id") == self.pending
                    and type(message.get("approved")) is bool and self.decision is None):
                self.decision = message["approved"]

    def __enter__(self):
        self.thread.start()
        if not self.ready.wait(4) or not self.url:
            self.closed.set()
            raise RuntimeError("confirmation channel unavailable")
        return self.url

    def __exit__(self, *args):
        self.closed.set()
        self.thread.join(timeout=2)

    def _worker(self):
        try:
            asyncio.run(self._listen())
        except Exception:
            self.failure = "二次确认通道已中断，任务已停止。"
        finally:
            self.ready.set()

    async def _listen(self):
        async with serve(self._session, "127.0.0.1", 0, origins=[None], max_size=8 << 20,
                         close_timeout=0.4, compression=None) as server:
            port = server.sockets[0].getsockname()[1]
            self.url = f"ws://127.0.0.1:{port}{self.path}"
            self.ready.set()
            while not self.closed.is_set() and not self.stop.is_set():
                await asyncio.sleep(0.04)

    async def _session(self, client):
        if self.used or client.request.path != self.path:
            await client.close(1008)
            return
        self.used = True
        try:
            first = await asyncio.wait_for(client.recv(), 5)
            event = json.loads(first)
            data = event["data"]
            if (event["type"] != "session.create" or data.get("mode") != "background"
                    or data.get("target_app") != self.app or data.get("capture", "app") != "app"
                    or data.get("confirmations") is False):
                self.failure = "后台会话与选定的目标不一致，已停止。"
                return
            async with connect(self.upstream, proxy=None, max_size=8 << 20, compression=None,
                               open_timeout=5, close_timeout=0.4) as brain:
                await brain.send(first)
                jobs = [asyncio.create_task(self._from_client(client, brain)),
                        asyncio.create_task(self._from_brain(brain, client))]
                try:
                    done, _ = await asyncio.wait(jobs, return_when=asyncio.FIRST_COMPLETED)
                    for job in done:
                        job.result()
                finally:
                    for job in jobs:
                        job.cancel()
                    await asyncio.gather(*jobs, return_exceptions=True)
        except ConnectionClosed:
            pass
        except Exception:
            self.failure = self.failure or "二次确认通道异常，任务已停止。"

    async def _from_client(self, client, brain):
        async for message in client:
            if isinstance(message, str):
                event = json.loads(message)
                if event["type"] in ("confirm.reply", "session.create"):
                    raise ValueError("unexpected control event")
                if event["type"] == "input.text.append":
                    # The CLI accepts a fixed WebSocket path. Bind this one task
                    # to a random ticket, keeping the prompt off its command line.
                    if self.started or event["data"]["text"] != self.token:
                        raise ValueError("invalid task")
                    event["data"]["text"] = self.task
                    message = json.dumps(event)
                    self.started = True
            await brain.send(message)

    async def _from_brain(self, brain, client):
        async for message in brain:
            event = json.loads(message) if isinstance(message, str) else {}
            kind = event.get("type")
            if kind == "confirm.request":
                data = event["data"]
                key = data["confirm_id"]
                summary = data["summary"]
                if (not self.started or not isinstance(key, str) or not key or len(key) > 128 or key in self.answered
                        or not isinstance(summary, str) or not summary.strip() or len(summary) > 32768):
                    raise ValueError("invalid confirmation")
                self.answered.add(key)
                approved = await self._ask(key, summary, data["countdown_s"])
                approved = approved and not self.stop.is_set() and not self.closed.is_set()
                await brain.send(json.dumps({
                    "type": "confirm.reply", "session": event["session"],
                    "id": "evt_" + secrets.token_hex(16), "ts": time.monotonic(),
                    "data": {"confirm_id": key, "approved": approved},
                }))
                continue
            if kind == "error" and event["data"].get("code") in ("max_turns", "stuck", "timeout"):
                self.stop_code = event["data"]["code"]
            if kind == "computer.safety.finished" and event["data"].get("outcome") == "block":
                # The planner can skip a repeated step and still finish with a
                # different action. Only its terminal 'stuck' event ends that task.
                if event["data"].get("reason") != "repeated action":
                    self.failure = "Freefall 的安全规则禁止了这一步，无法通过二次确认放行。"
            await client.send(message)

    async def _ask(self, key, summary, countdown):
        # Leave time to return the decision before the upstream or task deadline.
        seconds = min(60, int(countdown), int(self.deadline - time.monotonic())) - 2
        if self.failure or self.stop.is_set() or self.closed.is_set():
            return False
        if seconds <= 0:
            self.failure = "任务即将超时，未执行待确认的操作。"
            return False
        if self.auto:
            return True
        expires = time.monotonic() + seconds
        with self.lock:
            self.pending, self.decision = key, None
        try:
            self.notify("confirm", summary, id=key, seconds=seconds)
            while not self.stop.is_set() and not self.closed.is_set():
                with self.lock:
                    decision = self.decision
                if time.monotonic() >= expires:
                    self.failure = "二次确认超时，已停止任务。"
                    return False
                if decision is not None:
                    if not decision:
                        self.failure = "已拒绝本步操作，任务已停止。"
                    return decision
                await asyncio.sleep(0.04)
            return False
        finally:
            with self.lock:
                self.pending = self.decision = None
