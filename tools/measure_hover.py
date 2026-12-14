"""Check a real starter export and measure stdio requests against prebuilt language tools."""
import argparse
import copy
import json
import math
from pathlib import Path
from queue import Queue
import statistics
import subprocess
import tempfile
from threading import Thread
import time


class Client:
    def __init__(self, process, config):
        self.process = process
        self.uri = config.as_uri()
        self.version = self.request_id = 0
        self.messages = Queue()
        Thread(target=self.read, daemon=True).start()

    def read(self):
        try:
            stream = self.process.stdout
            while header := stream.readline():
                assert header.startswith(b"Content-Length: "), header
                size = int(header.split(b":")[1])
                separator = stream.readline()
                assert separator == b"\r\n"
                self.messages.put(json.loads(stream.read(size)))
            raise EOFError("Language server closed stdout")
        except Exception as error:
            self.messages.put(error)

    def send(self, method, params, request=False):
        message = dict(jsonrpc="2.0", method=method, params=params)
        if request:
            self.request_id += 1
            message["id"] = self.request_id
        body = json.dumps(message).encode()
        self.process.stdin.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
        self.process.stdin.flush()
        if request:
            while True:
                reply = self.messages.get(timeout=10)
                if isinstance(reply, Exception):
                    raise reply
                if reply.get("method") == "textDocument/publishDiagnostics":
                    assert not reply["params"]["diagnostics"], reply
                    continue
                assert reply.get("id") == self.request_id and "result" in reply, reply
                return reply["result"]

    def edit(self, text, stale=False):
        if not stale:
            self.version += 1
        key = dict(uri=self.uri, version=self.version - int(stale))
        if self.version == 1:
            item = dict(key, languageId="myr", text=text)
            self.send("textDocument/didOpen", dict(textDocument=item))
        else:
            self.send("textDocument/didChange", dict(textDocument=key, contentChanges=[dict(text=text)]))

    def ask(self, method, column, line=0):
        params = dict(textDocument=dict(uri=self.uri), position=dict(line=line, character=column))
        return self.send("textDocument/" + method, params, request=True)


def replace(path, text):
    temporary = path.with_suffix(".next")
    temporary.write_text(text, encoding="utf-8")
    temporary.replace(path)


def check_provenance(client, target, config, catalog):
    cases = [
        ("screen home [profile]", "home", "profile", "title", '"profile"', "ApplicationPane"),
        ("screen home {panes:{profile:{wrap:true}}}", "home", "true", "wrap", "true", "UserScreen"),
        ("screen reader {panes:{profile:{wrap:true}}} [profile]", "reader", "true", "wrap", "true", "UserScreen"),
    ]
    for declaration, screen, token, key, expected, layer in cases:
        text = "pane profile {wrap:false}\n" + declaration
        config.write_text(text, encoding="utf-8")
        result = json.loads(subprocess.check_output([
            target / "myr-config", "explain", config, "--catalog", catalog,
            "--screen", screen, "--pane", "profile", "--setting", "/" + key,
        ], timeout=10))
        assert result["value"] == expected and result["layer"] == layer, result
        assert result["description"] == ("Profile title" if key == "title" else "Wrap long lines")
        source = result["source"]
        assert source["name"] == ("app.myr" if key == "title" else str(config))
        name = source["name"] if key == "title" else client.uri
        location = f"{name}:{source['line']}:{source['column']}"
        span = f"bytes {source['bytes']['start']}..{source['bytes']['end']}"
        client.edit(text)
        start = declaration.index(token)
        hover = client.ask("hover", start + 1, 1)
        message = hover["contents"]["value"]
        assert result["description"] in message, message
        assert f"{screen}: {expected} ({layer}, {location}, {span})" in message, message
        assert hover["range"] == dict(start=dict(line=1, character=start),
                                      end=dict(line=1, character=start + len(token)))
        if screen == "reader":
            assert "home:" not in message
            global_hover = client.ask("hover", 21)["contents"]["value"]
            assert "home: false" in global_hover and "reader: true" in global_hover


def check_invalidation(client, folder, catalog, base):
    palette = folder / "test.json5"
    replace(palette, "{base:'paper'}")
    client.edit("pane profile {wrap:false}\napp {theme:'custom',themes:{custom:{file:'test.json5'}}}")
    assert "home: false" in client.ask("hover", 21)["contents"]["value"]
    replace(palette, "{")
    assert "UserPane" not in client.ask("hover", 21)["contents"]["value"]
    replace(palette, "{base:'slate'}")
    assert "home: false" in client.ask("hover", 21)["contents"]["value"]
    replace(catalog, json.dumps(base).replace("Wrap long lines", "Updated wrap help"))
    assert "Updated wrap help" in client.ask("hover", 21)["contents"]["value"]
    replace(catalog, json.dumps(base))
    assert "Wrap long lines" in client.ask("hover", 21)["contents"]["value"]


def distribution(samples):
    ordered = sorted(samples)
    return dict(median=statistics.median(ordered), p95=ordered[math.ceil(.95 * len(ordered)) - 1],
                maximum=ordered[-1])


def measure(client, count, samples):
    client.edit("pane profile {wrap:false}")
    message = client.ask("hover", 21)["contents"]["value"]
    assert message.count(": false (UserPane,") == count and "Wrap long lines" in message
    warm, hover, completion, total = [], [], [], []
    for _ in range(samples):
        start = time.perf_counter_ns()
        answer = client.ask("hover", 21)
        warm.append((time.perf_counter_ns() - start) / 1e6)
        assert answer["contents"]["value"] == message

    for index in range(samples):
        final = "true" if index % 2 == 0 else "false"
        start = time.perf_counter_ns()
        for value in ("true", "false", final):
            client.edit("pane profile {wrap:" + value + "}")
        client.edit("pane profile {wrap:'stale'}", stale=True)
        answer = client.ask("hover", 21)
        after_hover = time.perf_counter_ns()
        items = client.ask("completion", 14)
        end = time.perf_counter_ns()
        hover.append((after_hover - start) / 1e6)
        completion.append((end - after_hover) / 1e6)
        total.append((end - start) / 1e6)
        assert answer["contents"]["value"].count(f": {final} (UserPane,") == count
        assert any(item["label"] == "wrap" for item in items)
    return dict(screens=count, samples=samples, warm_hover_ms=distribution(warm),
                edits_to_hover_ms=distribution(hover), completion_ms=distribution(completion),
                edits_through_completion_ms=distribution(total))


def run(target, folder, samples):
    config, catalog = folder / "user.myr", folder / "sample.json"
    subprocess.run([target / "examples/starter", "--export-catalog", catalog], check=True, timeout=10)
    base = json.loads(catalog.read_bytes())
    panes = {pane["definition"]["name"]["value"]: pane for pane in base["panes"]}
    assert "profile form" in panes["profile"]["description"]
    assert not panes["panes"]["description"] and not panes["themes"]["description"]
    panes["profile"]["settings"] = [
        dict(path=["wrap"], description="Wrap long lines", kind="boolean"),
        dict(path=["title"], description="Profile title", kind="string"),
    ]
    replace(catalog, json.dumps(base))
    with subprocess.Popen([target / "myr-lsp", "--stdio", "--catalog", catalog],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
        try:
            client = Client(process, config)
            info = client.send("initialize", dict(processId=None, capabilities={}), request=True)
            print(json.dumps(dict(server=info["serverInfo"], profile=target.name)))
            client.send("initialized", {})
            check_provenance(client, target, config, catalog)
            check_invalidation(client, folder, catalog, base)
            for count in (1, 4, 8, 16, 32, 64, 128, 256):
                while len(base["screens"]) < count:
                    screen = copy.deepcopy(base["screens"][0])
                    screen["name"]["value"] = "screen" + str(len(base["screens"]))
                    base["screens"].append(screen)
                replace(catalog, json.dumps(base))
                print(json.dumps(measure(client, count, samples)), flush=True)
            client.send("shutdown", None, request=True)
            client.send("exit", None)
            process.stdin.close()
            status = process.wait(timeout=5)
            assert status == 0, status
        finally:
            if process.poll() is None:
                process.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", type=Path, help="e.g. target/debug or target/release")
    parser.add_argument("--samples", type=int, default=21)
    args = parser.parse_args()
    if args.samples < 1:
        parser.error("--samples must be positive")
    with tempfile.TemporaryDirectory(prefix="myr-hover-") as directory:
        run(args.target.resolve(), Path(directory).resolve(), args.samples)
