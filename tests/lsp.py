"""Standard stdio LSP lifecycle with synthetic documents; no editor configuration."""
import json
from pathlib import Path
from queue import Queue
import subprocess
import sys
from threading import Thread
from urllib.parse import quote

process = subprocess.Popen([str(Path(sys.argv[1]).resolve()), '--stdio'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
messages = Queue()
def read_messages():
    try:
        while header := process.stdout.readline():
            assert header.startswith(b'Content-Length: '), header
            length = int(header.split(b':', 1)[1])
            assert process.stdout.readline() == b'\r\n'
            messages.put(json.loads(process.stdout.read(length)))
    except Exception as error:
        messages.put(error)
Thread(target=read_messages, daemon=True).start()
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
uri = 'file:///synthetic/' + quote('🦀.myr')
valid = "pane 'café 😀' {custom:{values:[true,0x2,],}}\nscreen Main ['café 😀' empty]"
try:
    send('initialize', dict(processId=None, capabilities={}), 1)
    capabilities = receive()['result']['capabilities']
    assert capabilities['positionEncoding'] == 'utf-16'
    assert capabilities['documentFormattingProvider']
    send('initialized', {})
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
    send('shutdown', None, 9)
    assert receive()['id'] == 9
    send('exit')
    process.stdin.close()
    assert process.wait(timeout=5) == 0
    assert process.stderr.read() == b''
    print('LSP protocol: diagnostics, edits, Unicode, symbols, navigation and shutdown passed')
finally:
    if process.poll() is None:
        process.terminate()
        try: process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
