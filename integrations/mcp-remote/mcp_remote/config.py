"""Trusted local package configuration; secrets never belong in world JSON."""
import os
import json
import re
from pathlib import Path
from urllib.parse import urlsplit

from shakedown_part.errors import invalid

CATALOG = json.loads(Path(__file__).with_name("presets.json").read_text())
PRESETS = {entry["id"]: entry.get("url") for entry in CATALOG}


def endpoint(config):
    url = config.get("url") or PRESETS.get(config.get("preset"))
    if not isinstance(url, str):
        raise invalid("server requires url or a known preset")
    parsed = urlsplit(url)
    local = parsed.hostname in ("localhost", "127.0.0.1", "::1")
    if parsed.username or parsed.password or parsed.fragment or parsed.query or not parsed.hostname:
        raise invalid("MCP URL must not contain credentials, query strings or fragments")
    if parsed.scheme != "https" and not (parsed.scheme == "http" and local):
        raise invalid("MCP URL requires HTTPS (HTTP is allowed only on loopback)")
    return url


def credential(config):
    if "token" in config:
        raise invalid("Use token_env or token_file, never put a token in world configuration")
    if config.get("token_env") and config.get("token_file"):
        raise invalid("Choose token_env or token_file")
    token = None
    if config.get("token_env"):
        token = os.environ.get(config["token_env"])
    if config.get("token_file"):
        path = Path(config["token_file"])
        if not path.is_absolute():
            raise invalid("token_file must be an absolute path")
        try:
            token = path.read_text().strip()
        except OSError:
            raise invalid("Cannot read MCP token_file") from None
    if (config.get("token_env") or config.get("token_file")) and not token:
        raise invalid("Configured MCP credential is missing")
    if token and ("\n" in token or "\r" in token):
        raise invalid("Invalid MCP credential")
    return token


def servers(config):
    entries = config.get("servers") if isinstance(config, dict) else None
    if not isinstance(entries, dict) or not entries or len(entries) > 16:
        raise invalid("Configure between one and sixteen MCP servers")
    for name, entry in entries.items():
        if not re.fullmatch(r"[a-z][a-z0-9_-]{0,39}", name) or not isinstance(entry, dict):
            raise invalid("Invalid MCP server configuration")
        for key in ("read_tools", "write_tools"):
            names = entry.get(key, [])
            if not isinstance(names, list) or any(not isinstance(x, str) or not x for x in names):
                raise invalid(f"{key} must be an explicit list of tool names")
        if set(entry.get("read_tools", [])) & set(entry.get("write_tools", [])):
            raise invalid("A tool cannot be both read and write")
    return entries


def make_transport(config, factory):
    from .stdio import StdioTransport
    preset = next((p for p in CATALOG if p["id"] == config.get("preset")), {})
    command = config.get("command") or preset.get("command")
    if command is None:
        return factory(endpoint(config), credential(config))
    if config.get("url") or any(config.get(k) for k in ("token", "token_env", "token_file")):
        raise invalid("Local MCP uses command and environment_files, not URL/bearer credentials")
    if not isinstance(command, list) or not command or any(not isinstance(x, str) or not x for x in command):
        raise invalid("command must be a nonempty argument array; shell strings are not supported")
    files = config.get("environment_files", {})
    if not isinstance(files, dict) or any(not re.fullmatch(r"[A-Z][A-Z0-9_]*", k) for k in files):
        raise invalid("environment_files must map environment variable names to private token files")
    if set(files) & {"PATH", "HOME", "LD_PRELOAD", "LD_LIBRARY_PATH", "PYTHONPATH", "NODE_OPTIONS"}:
        raise invalid("environment_files cannot override process configuration")
    env = {name: credential({"token_file": path}) for name, path in files.items()}
    try:
        return StdioTransport(command, env)
    except OSError:
        raise invalid("Cannot launch local MCP command; install its pinned executable first") from None
