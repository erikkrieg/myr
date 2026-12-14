"""Standard stdio LSP lifecycle with synthetic documents; no editor configuration."""
import json
from pathlib import Path
from queue import Queue
import subprocess
import sys
from threading import Thread
from urllib.parse import quote

server = str(Path(sys.argv[1]).resolve())
messages = Queue()
def read_messages(process):
    try:
        while header := process.stdout.readline():
            assert header.startswith(b'Content-Length: '), header
            length = int(header.split(b':', 1)[1])
            assert process.stdout.readline() == b'\r\n'
            messages.put(json.loads(process.stdout.read(length)))
    except Exception as error:
        messages.put(error)
def start(*options):
    process = subprocess.Popen([server, '--stdio', *options], stdin=subprocess.PIPE,
                               stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    Thread(target=read_messages, args=(process,), daemon=True).start()
    return process
def send(method, params=None, id=None):
    message = dict(jsonrpc='2.0', method=method)
    if params is not None: message['params'] = params
    if id is not None: message['id'] = id
    data = json.dumps(message, ensure_ascii=False).encode()
    process.stdin.write(f'Content-Length: {len(data)}\r\n\r\n'.encode() + data)
    process.stdin.flush()
def receive():
    message = messages.get(timeout=5)
    if isinstance(message, Exception): raise message
    return message
def initialize():
    send('initialize', dict(processId=None, capabilities={}), 1)
    capabilities = receive()['result']['capabilities']
    assert capabilities['positionEncoding'] == 'utf-16'
    assert capabilities['documentFormattingProvider']
    send('initialized', {})

def shutdown():
    send('shutdown', None, 9)
    assert receive()['id'] == 9
    send('exit')
    process.stdin.close()
    assert process.wait(timeout=5) == 0
    assert process.stderr.read() == b''

def completion_checks():
    document = dict(uri=uri)
    send('textDocument/didOpen', dict(textDocument=dict(uri=uri, languageId='myr', version=1, text='')))
    assert receive()['params']['diagnostics'] == []
    version = 1

    def change(text):
        nonlocal version
        version += 1
        send('textDocument/didChange', dict(textDocument=dict(uri=uri, version=version),
                                            contentChanges=[dict(text=text)]))
        params = receive()['params']
        assert params['version'] == version
        return params['diagnostics']

    def complete(column):
        send('textDocument/completion', dict(textDocument=document, position=dict(line=0, character=column)), 12)
        return receive()['result']

    for draft, column, label, start_col, end_col, expected, tail in [
        ('pane profile {wr', 16, 'wrap', 14, 16, 'pane profile {"wrap"', ':true}'),
        ('screen home {panes:{profile:{wr', 31, 'wrap', 29, 31,
         'screen home {panes:{profile:{"wrap"', ':false}}}'),
        ("app {tag:'😀', navigationKeys:'shiftHjkl', extra:1}", 33, 'shiftHjkl', 30, 41,
         """app {tag:'😀', navigationKeys:"shiftHjkl", extra:1}""", ''),
        ("app {navigationKeys:'sh}", 23, 'shiftHjkl', 20, 23, 'app {navigationKeys:"shiftHjkl"}', ''),
    ]:
        change(draft)
        item, = [item for item in complete(column) if item['label'] == label]
        edit = item['textEdit']
        assert edit['range'] == dict(start=dict(line=0, character=start_col),
                                     end=dict(line=0, character=end_col)), edit
        raw = draft.encode('utf-16-le')
        result = (raw[:2 * start_col] + edit['newText'].encode('utf-16-le') + raw[2 * end_col:]).decode('utf-16-le')
        assert result == expected, result
        assert change(result + tail) == []

    change("app {navigationKeys:'😀'}")
    assert complete(22) == [] and complete(26) == []
    change('pane profile { // wr')
    assert complete(20) == []
    send('textDocument/didClose', dict(textDocument=document))
    assert receive()['params']['diagnostics'] == []

uri = 'file:///synthetic/' + quote('🦀.myr')
valid = "pane 'café 😀' {custom:{values:[true,0x2,],}}\nscreen Main ['café 😀' empty]"
process = start()
try:
    initialize()
    send('textDocument/didOpen', dict(textDocument=dict(uri=uri,languageId='myr',version=1,text=valid)))
    assert receive()['params']['diagnostics'] == []
    send('textDocument/documentSymbol', dict(textDocument=dict(uri=uri)), 2)
    assert len(receive()['result']) == 2
    at = dict(textDocument=dict(uri=uri), position=dict(line=1,character=16))
    send('textDocument/definition', at, 3)
    assert receive()['result']['range']['start'] == dict(line=0,character=5)
    send('textDocument/completion', dict(textDocument=dict(uri=uri),position=dict(line=1,character=13)), 4)
    assert any(item['label'] == 'café 😀' for item in receive()['result'])
    send('textDocument/hover', at, 5)
    assert receive()['result']['contents']['kind'] == 'plaintext'
    send('textDocument/formatting', dict(textDocument=dict(uri=uri),options=dict(tabSize=2,insertSpaces=True)), 10)
    formatted = receive()['result'][0]['newText']
    assert 'values: [\n' in formatted and '0x2' in formatted
    send('textDocument/didChange', dict(textDocument=dict(uri=uri,version=2),contentChanges=[dict(text="pane 'café 😀' {")]))
    assert receive()['params']['diagnostics'][0]['severity'] == 1
    send('textDocument/formatting', dict(textDocument=dict(uri=uri),options=dict(tabSize=2,insertSpaces=True)), 11)
    assert receive()['result'] == []
    send('textDocument/didChange', dict(textDocument=dict(uri=uri,version=3),contentChanges=[dict(text=valid)]))
    assert receive()['params']['diagnostics'] == []
    collision = valid + "\nscreen main ['café 😀']"
    send('textDocument/didChange', dict(textDocument=dict(uri=uri,version=4),contentChanges=[dict(text=collision)]))
    warnings = receive()['params']['diagnostics']
    assert len(warnings) == 1 and warnings[0]['severity'] == 2
    assert 'use "Main"' in warnings[0]['message']
    assert warnings[0]['range']['start'] == dict(line=2, character=7)
    related = warnings[0]['relatedInformation'][0]['location']
    assert related['uri'] == uri
    assert related['range']['start'] == dict(line=1, character=7)
    send('textDocument/didChange', dict(textDocument=dict(uri=uri,version=5),contentChanges=[dict(text=valid)]))
    assert receive()['params']['diagnostics'] == []
    send('textDocument/didChange', dict(textDocument=dict(uri=uri,version=2),contentChanges=[dict(text='bad')]))
    send('textDocument/documentSymbol', dict(textDocument=dict(uri=uri)), 6)
    assert receive()['id'] == 6
    send('textDocument/hover', {}, 7)
    assert receive()['error']['code'] == -32602
    send('unknown/request', {}, 8)
    assert receive()['error']['code'] == -32601
    send('textDocument/didClose', dict(textDocument=dict(uri=uri)))
    assert receive()['params']['diagnostics'] == []
    shutdown()
    catalog = Path(__file__).resolve().parents[1] / 'crates/myr-lsp/tests/fixtures/completion.catalog.json'
    process = start('--catalog', str(catalog))
    initialize()
    completion_checks()
    shutdown()
    print('LSP protocol: diagnostics, completion edits, Unicode, symbols, navigation and shutdown passed')
finally:
    if process.poll() is None:
        process.terminate()
        try: process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
