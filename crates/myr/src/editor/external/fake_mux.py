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
    (root / 'command').write_text(json.dumps(argv))
    if (root / 'simulated').exists():
        return
    child = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL, start_new_session=True)
    (root / 'pid').write_text(str(child.pid))


def mode():
    path = root / 'probe'
    return path.read_text() if path.exists() else 'running'


def command():
    argv = json.loads((root / 'command').read_text())
    if mode() == 'reused':
        return ['/bin/other', *argv[1:]]
    return argv


def probe():
    state = mode()
    log = root / 'probes'
    if state == 'transient':
        state = 'running' if log.exists() else 'offline'
    with log.open('a') as probes:
        probes.write(state + '\n')
    if state == 'offline':
        sys.exit(1)
    if state == 'malformed':
        print('{}')
        sys.exit(0)
    return state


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
        block = {'host_id': 'local-test', 'window_id': 'window:origin'}
        if payload['block_id'] == 'block:editor':
            if mode() == 'offline':
                sys.exit(1)
            block['options'] = {'command': command()}
        else:
            assert payload['block_id'] == 'block:origin'
        print(json.dumps({'block': block}))
    elif method == 'session.new_layer':
        assert payload['window_id'] == 'window:origin'
        assert payload['bounds'] == [0.1, 0.1, 0.8, 0.8]
        spawn(payload['layout']['block']['options']['command'])
        print(json.dumps({'layer_id': 'layer:editor', 'block_ids': ['block:editor']}))
    elif method == 'com.superlogical.terminal.process':
        assert payload['block_id'] == 'block:editor'
        print(json.dumps({'last_exit': 7 if probe() in ('exited', 'reused') else None}))
    elif method == 'block.close':
        assert payload['block_id'] == 'block:editor'
        close()
        print('{}')
    else:
        raise AssertionError(method)
elif 'list-panes' in args:
    assert args[:2] == ['--session', 'test']
    panes = [{'id': 3, 'is_plugin': False, 'tab_id': 9}]
    if (root / 'command').exists():
        panes.append({'id': 7, 'is_plugin': False, 'exited': probe() == 'exited',
                      'pane_command': ' '.join(command())})
    print(json.dumps(panes))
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
