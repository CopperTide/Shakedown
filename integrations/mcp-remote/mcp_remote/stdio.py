"""Line-delimited MCP for explicitly configured, trusted local programs (no shell)."""
import os
import selectors
import signal
import subprocess
import time
import itertools

from .transport import LIMIT, McpFailure, Transport, decode, result


class StdioTransport(Transport):
    def __init__(self, command, environment=None, timeout=30):
        env = {key: os.environ[key] for key in ("PATH", "HOME", "UV_CACHE_DIR", "XDG_CACHE_HOME") if key in os.environ}
        env.update(environment or {})
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.DEVNULL, env=env, start_new_session=True)
        self.selector = selectors.DefaultSelector()
        self.selector.register(self.process.stdout, selectors.EVENT_READ)
        self.ids, self.headers, self.buffer = itertools.count(1), {}, bytearray()
        self.timeout = timeout

    def rpc(self, method, params=None, notification=False):
        import json
        request_id = None if notification else next(self.ids)
        body = {"jsonrpc": "2.0", "method": method, "params": params or {}}
        if request_id is not None:
            body["id"] = request_id
        try:
            self.process.stdin.write(json.dumps(body).encode() + b"\n")
            self.process.stdin.flush()
            if notification:
                return {}
            return result(self._receive(request_id), request_id)
        except (BrokenPipeError, OSError):
            raise McpFailure("Local MCP process failed; request was not retried") from None

    def _receive(self, request_id):
        deadline, received = time.monotonic() + self.timeout, 0
        while time.monotonic() < deadline:
            while b"\n" in self.buffer:
                line, _, rest = self.buffer.partition(b"\n")
                self.buffer = bytearray(rest)
                message = decode(line)
                if isinstance(message, dict) and message.get("id") == request_id:
                    return message
            if not self.selector.select(max(0, deadline - time.monotonic())):
                break
            chunk = os.read(self.process.stdout.fileno(), 65536)
            received += len(chunk)
            if not chunk:
                raise McpFailure("Local MCP process ended without a response")
            if received > LIMIT:
                raise McpFailure("Local MCP response exceeded size limit")
            self.buffer.extend(chunk)
        raise McpFailure("Local MCP response timed out; request was not retried")

    def close(self):
        self.selector.close()
        if self.process.poll() is None:
            try:
                os.killpg(self.process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                self.process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                os.killpg(self.process.pid, signal.SIGKILL)
                self.process.wait()
        self.process.stdin.close()
        self.process.stdout.close()
