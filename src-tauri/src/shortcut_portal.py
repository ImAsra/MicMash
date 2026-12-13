"""Own a desktop shortcut session for the lifetime of the parent process."""
import hashlib
import json
import os
import sys
import uuid

def report(kind, value):
    print(json.dumps({kind: value}), flush=True)

def restore_kde_keypad(bus, bindings_by_id):
    """Some KDE portals lose Qt's KeypadModifier while converting KP_1 to a key sequence."""
    import dbus
    service = 'org.kde.kglobalaccel'
    if not bus.name_has_owner(service):
        return
    kde = dbus.Interface(bus.get_object(service, '/kglobalaccel'), 'org.kde.KGlobalAccel')
    component = 'org.linuxsoundboard.app'
    for action in kde.allActionsForComponent([component, '', '', '']):
        binding = bindings_by_id.get(str(action[1]))
        if not binding or binding['code'] not in {f'Numpad{i}' for i in range(10)}:
            continue
        plain = ord(binding['code'][-1])
        for modifier, mask in [('shift', 0x02000000), ('ctrl', 0x04000000),
                               ('alt', 0x08000000), ('meta', 0x10000000)]:
            if binding[modifier]:
                plain |= mask
        current = kde.shortcutKeys(action)
        if len(current) != 1 or list(current[0][0]) != [plain, 0, 0, 0]:
            continue
        keypad = (dbus.Array([plain | 0x20000000, 0, 0, 0], signature='i'),)
        if kde.globalShortcutAvailable(keypad, ''):
            kde.setForeignShortcutKeys(action, [keypad])

def run():
    import dbus
    from dbus.mainloop.glib import DBusGMainLoop
    from gi.repository import GLib

    bindings = json.loads(sys.stdin.readline())
    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    service = 'org.freedesktop.portal.Desktop'
    root = '/org/freedesktop/portal/desktop'
    interface = 'org.freedesktop.portal.GlobalShortcuts'
    desktop = bus.get_object(service, root)
    try:
        dbus.Interface(desktop, 'org.freedesktop.host.portal.Registry').Register(
            'org.linuxsoundboard.app', dbus.Dictionary({}, signature='sv'))
    except dbus.DBusException:
        # Older portals and already identified app processes can skip registration.
        pass
    proxy = dbus.Interface(desktop, interface)
    loop = GLib.MainLoop()
    # The Rust process keeps the write end open until exit or reconfiguration.
    GLib.io_add_watch(sys.stdin, GLib.PRIORITY_DEFAULT, GLib.IO_HUP, lambda *_: loop.quit())
    session = None
    paths = {}
    requested = []
    aliases = {' ': 'space', 'Space': 'space', 'Backspace': 'BackSpace', 'ArrowUp': 'Up',
               'ArrowDown': 'Down', 'ArrowLeft': 'Left', 'ArrowRight': 'Right', 'Enter': 'Return',
               'PageUp': 'Page_Up', 'PageDown': 'Page_Down', 'Delete': 'Delete'}
    import ctypes
    import ctypes.util
    xkb = ctypes.CDLL(ctypes.util.find_library('xkbcommon') or 'libxkbcommon.so.0')
    for path, key in bindings.items():
        name = aliases.get(key['key'], key['key'])
        code = key.get('code', '')
        if code.startswith('Numpad'):
            keypad = {'Decimal': 'Decimal', 'Add': 'Add', 'Subtract': 'Subtract',
                      'Multiply': 'Multiply', 'Divide': 'Divide', 'Enter': 'Enter',
                      'Equal': 'Equal', 'Comma': 'Separator'}
            suffix = code[6:]
            if suffix in keypad or suffix in tuple('0123456789'):
                name = 'KP_' + keypad.get(suffix, suffix)
        if len(name) == 1:
            symbol = xkb.xkb_utf32_to_keysym(ord(name.lower()[0]))
            buffer = ctypes.create_string_buffer(128)
            if xkb.xkb_keysym_get_name(symbol, buffer, len(buffer)) > 0:
                name = buffer.value.decode()
        mods = [v for k, v in [('ctrl','CTRL'), ('alt','ALT'), ('shift','SHIFT'), ('meta','LOGO')] if key[k]]
        trigger = '+'.join(mods + [name])
        sid = 'clip_' + hashlib.sha256((path + '\0' + trigger).encode()).hexdigest()[:24]
        paths[sid] = path
        requested.append((sid, {'description': os.path.basename(path), 'preferred_trigger': trigger}))
    def request(method, args, callback, options=None):
        token = 'micmash_' + uuid.uuid4().hex
        sender = bus.get_unique_name()[1:].replace('.', '_')
        path = f'{root}/request/{sender}/{token}'
        def response(code, result):
            receiver.remove()
            if code:
                report('status', 'Desktop shortcuts were declined. Focused shortcuts are available.')
                loop.quit()
                return
            try:
                callback(result)
            except Exception as error:
                report('status', f'Desktop shortcut setup failed: {error}')
                loop.quit()
        receiver = bus.add_signal_receiver(response, signal_name='Response', dbus_interface='org.freedesktop.portal.Request', bus_name=service, path=path)
        method(*args, dbus.Dictionary(dict(options or {}, handle_token=token), signature='sv'))
    def changed(handle, shortcuts):
        if str(handle) == session:
            active = [str(info.get('trigger_description', '')) for sid, info in shortcuts if str(sid) in paths]
            report('status', 'Desktop shortcuts: ' + ', '.join(filter(None, active)) if any(active) else 'No desktop shortcuts assigned. Focused shortcuts are available.')
    def bound(reply):
        changed(session, reply.get('shortcuts', []))
        assigned = {str(sid): bindings[paths[str(sid)]] for sid, _ in reply.get('shortcuts', []) if str(sid) in paths}
        try:
            restore_kde_keypad(bus, assigned)
        except dbus.DBusException as error:
            report('status', f'Check the keypad assignment in desktop shortcut settings: {error}')
    def created(result):
        nonlocal session
        session = str(result['session_handle'])
        request(proxy.BindShortcuts, [dbus.ObjectPath(session), dbus.Array(requested, signature='(sa{sv})'), ''],
                bound)
    def activated(handle, sid, timestamp, options):
        if str(handle) == session and str(sid) in paths:
            report('clip', paths[str(sid)])
    bus.add_signal_receiver(activated, signal_name='Activated', dbus_interface=interface, bus_name=service, path=root)
    bus.add_signal_receiver(changed, signal_name='ShortcutsChanged', dbus_interface=interface, bus_name=service, path=root)
    request(proxy.CreateSession, [], created, {'session_handle_token': 'micmash_' + uuid.uuid4().hex})
    loop.run()

if __name__ == '__main__':
    try:
        run()
    except Exception as error:
        report('status', f'Focused shortcuts only. Desktop shortcut service unavailable: {error}')
