#!/usr/bin/env python3
"""Synthetic CLI for the external-editor lifecycle tests; no server connection."""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys

root = Path(__file__).parent
args = sys.argv[1:]
with (root / 'calls').open('a') as calls:
    calls.write(json.dumps(args) + '\n')
with (root / 'temp-dirs').open('a') as dirs:
    dirs.write(json.dumps(os.environ.get('TMPDIR')) + '\n')
required_temp = root / 'required-temp'
if required_temp.exists() and os.environ.get('TMPDIR') != required_temp.read_text():
    print('There is no active session!', file=sys.stderr)
    sys.exit(1)


def spawn(argv):
    child = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL, start_new_session=True)
    (root / 'pid').write_text(str(child.pid))
    (root / 'command').write_text(' '.join(argv))


def close():
    (root / 'closed').touch()
    try:
        os.killpg(int((root / 'pid').read_text()), signal.SIGTERM)
    except (ProcessLookupError, FileNotFoundError):
        pass


if 'whoami' in args:
    print(json.dumps({'host_id': 'local-test'}))
elif 'api' in args:
    method, payload = args[-2], json.loads(args[-1])
    assert payload['session_id'] == 'session:test'
    if method == 'session.describe_block':
        assert payload['block_id'] == 'block:origin'
        print(json.dumps({'block': {'host_id': 'local-test', 'window_id': 'window:origin'}}))
    elif method == 'session.new_layer':
        assert payload['window_id'] == 'window:origin'
        assert payload['bounds'] == [0.1, 0.1, 0.8, 0.8]
        spawn(payload['layout']['block']['options']['command'])
        print(json.dumps({'layer_id': 'layer:editor', 'block_ids': ['block:editor']}))
    elif method == 'com.superlogical.terminal.process':
        print(json.dumps({'last_exit': None}))
    elif method == 'block.close':
        assert payload['block_id'] == 'block:editor'
        close()
        print('{}')
    else:
        raise AssertionError(method)
elif 'list-panes' in args:
    assert args[:2] == ['--session', 'test']
    print(json.dumps([{'id': 3, 'is_plugin': False, 'tab_id': 9},
                      {'id': 7, 'is_plugin': False, 'exited': False,
                       'pane_command': (root / 'command').read_text() if (root / 'command').exists() else ''}]))
elif 'run' in args:
    assert args[args.index('--tab-id') + 1] == '9'
    assert os.environ['ZELLIJ_PANE_ID'] == '3'
    assert '--floating' in args
    spawn(args[args.index('--') + 1:])
    if (root / 'reject').exists():
        print('Synthetic launcher failure', file=sys.stderr)
        sys.exit(1)
    print('terminal_7')
elif 'close-pane' in args:
    assert args[-1] == 'terminal_7'
    close()
else:
    raise AssertionError(args)
