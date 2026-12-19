"""End-to-end check in iTerm2, run by hand (not part of the unit run): a private core socket, a read-only client opened
in its own window, the second call reuses it, the core sees one control-mode read-only client, the window goes away
when the private server stops. Never touches another session. Needs iTerm2 with the Python API enabled."""
import asyncio, os, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import iterm2
from kovan_iterm2 import core_link as cl
core = cl.checked_core(cl.kovan_executable())
d = tempfile.mkdtemp(prefix='ke2e-'); os.chmod(d, 0o700)
sock = os.path.join(d, 's')
env = {'PATH': '/usr/bin:/bin', 'HOME': d, 'TERM': 'xterm-256color'}
subprocess.run([str(core), '-f', '/dev/null', '-S', sock, 'new-session', '-d', '-s', 'e2e', '-n', 'kovan-e2e', '/bin/sh'], check=True, env=env)
argv = cl.attach_argv(core, cl.check_target(cl.Target(socket=sock, session='e2e')), read_only=True)
log = []
async def run(connection):
    log.append(('first', await cl.open_window(connection, argv, 'KOVAN e2e')))
    await asyncio.sleep(3)
    log.append(('second', await cl.open_window(connection, argv, 'KOVAN e2e')))
    app = await iterm2.async_get_app(connection)
    gateways = []
    for w in app.windows:
        for t in w.tabs:
            for s in t.sessions:
                if await s.async_get_variable(cl.VARIABLE) == cl.identity(argv):
                    gateways.append((w, s))
    log.append(('gateway windows', len(gateways)))
    tmux_titles = [await t.async_get_variable('title') for w in app.windows for t in w.tabs]
    log.append(('tabs total', len(tmux_titles)))
    clients = subprocess.run([str(core), '-S', sock, 'list-clients', '-F', '#{client_control_mode} #{client_readonly}'], capture_output=True, text=True, env=env).stdout.split()
    log.append(('core clients control,readonly', clients))
    subprocess.run([str(core), '-S', sock, 'kill-server'], env=env)
    await asyncio.sleep(2)
    for w, s in gateways:
        try: await w.async_close(force=True)
        except Exception as e: log.append(('close', repr(e)))
iterm2.run_until_complete(run)
for item in log: print(item)
