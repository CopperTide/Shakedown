"""Run external tools under Shakedown gates and traces, without claiming SaaS rollback."""
from dataclasses import dataclass, field

import jsonschema
from shakedown_part import Part, cant_restore, unknown
from shakedown_part.errors import invalid

from .config import credential, endpoint, servers
from .transport import McpFailure, Transport


def tool(name, effect, description, call=False):
    properties = {"server": {"type": "string"}}
    required = ["server"]
    if call:
        properties.update(tool={"type": "string"}, arguments={"type": "object"})
        required += ["tool", "arguments"]
    return {"name": name, "description": description, "effect": effect,
            "inputSchema": {"type": "object", "properties": properties,
                            "required": required, "additionalProperties": False}}


TOOLS = [tool("mcp_list", "read", "List configured MCP tools and their argument schemas."),
         tool("mcp_read", "read", "Call a configured read-only MCP tool. Discover arguments with mcp_list.", True),
         tool("mcp_write", "write", "Call an explicitly enabled MCP write tool. External state cannot be rewound.", True)]


@dataclass
class Server:
    transport: Transport
    tools: dict
    reads: set
    writes: set
    constraints: dict = field(default_factory=dict)
    observation: dict = field(default_factory=dict)

    def catalog(self):
        return [{**self.tools[name], "effect": "read" if name in self.reads else "write"}
                for name in sorted(self.reads | self.writes)]


def connect(config, factory):
    transport = factory(endpoint(config), credential(config))
    try:
        transport.initialize()
        tools = transport.tools()
        reads, writes = set(config.get("read_tools", [])), set(config.get("write_tools", []))
        if (reads | writes) - tools.keys():
            raise invalid("Configured tool is absent from the server catalog")
        for name in reads:
            if tools[name].get("annotations", {}).get("readOnlyHint") is False:
                raise invalid("Server marks a configured read tool as mutating")
        for name in reads | writes:
            schema = tools[name]["inputSchema"]
            reject_remote_refs(schema)
            jsonschema.validators.validator_for(schema).check_schema(schema)
        constraints = config.get("argument_constraints", {})
        if not isinstance(constraints, dict) or set(constraints) - (reads | writes):
            raise invalid("argument_constraints must name enabled tools")
        for schema in constraints.values():
            reject_remote_refs(schema)
            jsonschema.Draft202012Validator.check_schema(schema)
        return Server(transport, tools, reads, writes, constraints)
    except Exception:
        transport.close()
        raise


def reject_remote_refs(value):
    if isinstance(value, dict):
        for key, child in value.items():
            if key in ("$ref", "$dynamicRef") and (not isinstance(child, str) or not child.startswith("#")):
                raise invalid("External schema references are not supported")
            reject_remote_refs(child)
    elif isinstance(value, list):
        for child in value:
            reject_remote_refs(child)


class RemoteMcp(Part):
    def __init__(self, factory=Transport):
        self.instances = {}
        self.factory = factory

    def describe(self):
        return {"name": "mcp-remote", "version": "0.1.0", "protocol": 1,
                "restore": {"exact": "none", "approximate": False}, "uses_clock": False,
                "fingerprint": {"adapter": "mcp-remote/1"}, "tools": TOOLS,
                "system": {"kind": "mcp", "product": "External MCP servers", "simulated": False}}

    def start(self, instance, config, seed, clock_ms, from_=None):
        if from_ is not None:
            raise cant_restore("External MCP state cannot be restored or replayed")
        if instance in self.instances:
            raise invalid("MCP instance already exists")
        connected = {}
        try:
            for name, entry in servers(config).items():
                connected[name] = connect(entry, self.factory)
        except (McpFailure, jsonschema.SchemaError) as error:
            for server in connected.values():
                server.transport.close()
            raise invalid(str(error) if isinstance(error, McpFailure) else "Invalid tool input schema") from None
        except Exception:
            for server in connected.values():
                server.transport.close()
            raise
        self.instances[instance] = connected

    def _instance(self, instance):
        if instance not in self.instances:
            raise unknown("Unknown MCP instance")
        return self.instances[instance]

    def call_tool(self, instance, name, args, clock_ms):
        schema = next((t for t in TOOLS if t["name"] == name), None)
        if schema is None:
            return {"error": "Unknown MCP bridge tool", "reads": [], "writes": []}
        try:
            jsonschema.validate(args, schema["inputSchema"])
        except jsonschema.ValidationError:
            return {"error": "Invalid bridge arguments", "reads": [], "writes": []}
        server = self._instance(instance).get(args["server"])
        if server is None:
            return {"error": "Unknown configured MCP server", "reads": [], "writes": []}
        if name == "mcp_list":
            return {"result": {"tools": server.catalog()}, "reads": [], "writes": []}
        return self._call(server, name, args)

    def _call(self, server, name, args):
        allowed = server.reads if name == "mcp_read" else server.writes
        if args["tool"] not in allowed:
            return {"error": "Tool is not enabled for this effect", "reads": [], "writes": []}
        try:
            jsonschema.validate(args["arguments"], server.tools[args["tool"]]["inputSchema"])
            jsonschema.validate(args["arguments"], server.constraints.get(args["tool"], {}))
        except jsonschema.ValidationError:
            return {"error": "Arguments do not match the remote tool schema", "reads": [], "writes": []}
        key = "remote/" + args["server"]
        output = {"reads": [key], "writes": [key] if name == "mcp_write" else []}
        try:
            response = server.transport.rpc("tools/call", {"name": args["tool"], "arguments": args["arguments"]})
            server.observation = {"tool": args["tool"], "response": response}
            output["result"] = response
            if response.get("isError"):
                output["error"] = "Remote MCP tool reported an error; see recorded result"
        except McpFailure as error:
            output["error"] = str(error)
            server.observation = {"tool": args["tool"], "outcome": "unknown", "error": str(error)}
        return output

    def inspect(self, target, keys):
        if "instance" not in target:
            raise cant_restore("External MCP servers have no saved state")
        docs = {"remote/" + name: {"last_observation": server.observation, "restorable": False}
                for name, server in self._instance(target["instance"]).items()}
        return {"docs": {key: docs.get(key) for key in keys} if keys else docs}

    def save(self, instance, save, dir):
        raise cant_restore("External MCP state cannot be saved")

    def diff(self, a, b):
        raise cant_restore("External MCP state cannot be compared from saves")

    def drop_save(self, save):
        pass

    def stop(self, instance):
        for server in self.instances.pop(instance, {}).values():
            server.transport.close()

    def usage(self):
        return {"bytes": 0}
