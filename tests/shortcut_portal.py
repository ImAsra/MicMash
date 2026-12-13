"""Run with dbus-run-session -- python3 tests/shortcut_portal.py."""
import json
import subprocess
import sys
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName('org.freedesktop.portal.Desktop', bus)
interface = 'org.freedesktop.portal.GlobalShortcuts'
root = '/org/freedesktop/portal/desktop'
session = root + '/session/test/micmash'
loop = GLib.MainLoop()
requests = []

class Request(dbus.service.Object):
    @dbus.service.signal('org.freedesktop.portal.Request', signature='ua{sv}')
    def Response(self, code, result):
        pass

class Portal(dbus.service.Object):
    def respond(self, sender, options, result):
        path = root + '/request/' + sender[1:].replace('.', '_') + '/' + options['handle_token']
        req = Request(bus, path)
        requests.append(req)
        GLib.idle_add(req.Response, 0, result)
        return path

    @dbus.service.method(interface, in_signature='a{sv}', out_signature='o', sender_keyword='sender')
    def CreateSession(self, options, sender=None):
        return self.respond(sender, options, {'session_handle': session})

    @dbus.service.method(interface, in_signature='oa(sa{sv})sa{sv}', out_signature='o', sender_keyword='sender')
    def BindShortcuts(self, handle, shortcuts, parent, options, sender=None):
        sid, props = shortcuts[0]
        assert handle == session and props['preferred_trigger'] == 'CTRL+ALT+KP_1'
        active = dbus.Array([(sid, {'trigger_description': 'Ctrl+Alt+Num+1'})], signature='(sa{sv})')
        GLib.timeout_add(100, self.Activated, session, sid, 1, {})
        return self.respond(sender, options, {'shortcuts': active})

    @dbus.service.signal(interface, signature='osta{sv}')
    def Activated(self, handle, sid, timestamp, options):
        pass

portal = Portal(bus, root)
proc = subprocess.Popen([sys.executable, 'src-tauri/src/shortcut_portal.py'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
received = []
def receive(*_):
    line = proc.stdout.readline()
    if not line:
        loop.quit()
        return False
    received.append(json.loads(line))
    if 'clip' in received[-1]:
        loop.quit()
    return True
try:
    binding = dict(key='1', code='Numpad1', ctrl=True, alt=True, shift=False, meta=False)
    proc.stdin.write(json.dumps({'/clips/bonk.wav': binding}) + '\n')
    proc.stdin.flush()
    GLib.io_add_watch(proc.stdout, GLib.PRIORITY_DEFAULT, GLib.IO_IN, receive)
    GLib.timeout_add_seconds(5, loop.quit)
    loop.run()
    assert received == [{'status':'Desktop shortcuts: Ctrl+Alt+Num+1'}, {'clip':'/clips/bonk.wav'}], received
finally:
    proc.stdin.close()
    proc.wait(timeout=3)
