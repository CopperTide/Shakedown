"""List official presets, inspect tools, and generate a local runtime config without copying secrets."""
import argparse
import json
from pathlib import Path

from shakedown_part import PartError
from .config import CATALOG, PRESETS, make_transport
from .transport import McpFailure, Transport


def arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--preset", choices=sorted(PRESETS))
    parser.add_argument("--url")
    parser.add_argument("--token-file")
    parser.add_argument("--read", action="append", default=[])
    parser.add_argument("--write", action="append", default=[])
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if not args.list and not (args.preset or args.url):
        parser.error("Provide --list, --preset or --url")
    return args


def inspect(entry):
    client = make_transport(entry, Transport)
    try:
        client.initialize()
        return client.tools()
    finally:
        client.close()


def main():
    args = arguments()
    if args.list:
        for entry in CATALOG:
            print(f"{entry['id']}: {entry['name']} | {entry['auth']} | {entry['docs']}")
        return 0
    entry = {key: value for key, value in {"preset": args.preset, "url": args.url, "token_file": args.token_file}.items() if value}
    try:
        tools = inspect(entry)
        if (set(args.read) | set(args.write)) - tools.keys():
            raise ValueError("Requested tool was absent from this server's catalog")
        if set(args.read) & set(args.write):
            raise ValueError("A tool cannot be both read and write")
        print(json.dumps({"tools": list(tools.values())}, indent=2))
        if args.output:
            entry.update(read_tools=args.read, write_tools=args.write)
            with args.output.open("x") as output:
                json.dump({"servers": {(args.preset or "custom").replace('-', '_'): entry}}, output, indent=2)
    except (PartError, McpFailure, ValueError, FileExistsError) as error:
        print(f"Setup incomplete: {error}")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
