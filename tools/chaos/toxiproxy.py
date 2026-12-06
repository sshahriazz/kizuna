"""A small client for Toxiproxy's HTTP API (slice 2.6), standard library only.

Toxiproxy (MIT, Shopify) sits between a client and a server as a TCP proxy,
and breaks the connection on request. The chaos tooling puts it between the
load clients and `kizuna serve`:

- **cut**: the proxy stops. Every connection through it is reset and new
  ones are refused until `restore`, as when a network drops.
- **stall**: data stops flowing, but connections stay open (a `timeout`
  toxic of 0). Only heartbeats notice it, as with a black-holed route.
- **latency**: adds delay (and jitter) both ways.

API reference: https://github.com/Shopify/toxiproxy#http-api
"""

import json
import urllib.error
import urllib.request

DEFAULT_API = "http://127.0.0.1:8475"


class ToxiproxyError(RuntimeError):
    pass


class Toxiproxy:
    def __init__(self, api=DEFAULT_API):
        self.api = api.rstrip("/")

    def _call(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(
            self.api + path, data=data, method=method,
            headers={"content-type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=5) as r:
                raw = r.read()
        except urllib.error.HTTPError as e:
            raise ToxiproxyError(f"{method} {path}: {e.code} {e.read()[:200]!r}") from e
        except OSError as e:
            raise ToxiproxyError(f"no Toxiproxy at {self.api} ({e})") from e
        return json.loads(raw) if raw else None

    def up(self):
        """Whether the Toxiproxy server answers."""
        try:
            self._call("GET", "/version")
            return True
        except ToxiproxyError:
            return False

    def create(self, name, listen, upstream):
        """A proxy `name` from `listen` to `upstream` (host:port), made anew."""
        self.delete(name)
        return self._call("POST", "/proxies",
                          {"name": name, "listen": listen, "upstream": upstream, "enabled": True})

    def delete(self, name):
        try:
            self._call("DELETE", f"/proxies/{name}")
        except ToxiproxyError as e:
            if ": 404 " not in str(e):
                raise

    def cut(self, name):
        """Reset every connection through `name` and refuse new ones."""
        self._call("POST", f"/proxies/{name}", {"enabled": False})

    def restore(self, name):
        """Undo `cut`: `name` accepts connections again."""
        self._call("POST", f"/proxies/{name}", {"enabled": True})

    def stall(self, name):
        """Stop data both ways; connections stay open until `clear`."""
        for stream in ("upstream", "downstream"):
            self._call("POST", f"/proxies/{name}/toxics", {
                "name": f"stall_{stream}", "type": "timeout", "stream": stream,
                "attributes": {"timeout": 0}})

    def latency(self, name, ms, jitter=0):
        """Delay data both ways by `ms` (± `jitter`) milliseconds."""
        for stream in ("upstream", "downstream"):
            self._call("POST", f"/proxies/{name}/toxics", {
                "name": f"latency_{stream}", "type": "latency", "stream": stream,
                "attributes": {"latency": int(ms), "jitter": int(jitter)}})

    def clear(self, name):
        """Remove every toxic from `name` (stall, latency)."""
        for toxic in self._call("GET", f"/proxies/{name}/toxics") or []:
            self._call("DELETE", f"/proxies/{name}/toxics/{toxic['name']}")
