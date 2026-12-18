"""MicMash's isolated Linux JACK effects rack. One JSON request per line."""
import json
import os
from pathlib import Path
import subprocess
import sys

prefix = Path(sys.argv[1])
binary = prefix / 'lib/carla'
if not binary.is_dir():
    binary = prefix / 'lib64/carla'
sys.path.insert(0, str(prefix / 'share/carla'))


def discover(path):
    kind = path.suffix[1:].lower()
    if kind not in ('vst3', 'lv2') or not path.is_absolute():
        raise ValueError('Select an installed .vst3 or .lv2 bundle.')
    result = subprocess.run([binary / 'carla-discovery-native', kind, path],
                            capture_output=True, timeout=25, text=True, errors='replace')
    found = []
    fields = {}
    for line in result.stdout.splitlines():
        if not line.startswith('carla-discovery::'):
            continue
        _, key, value = line.split('::', 2)
        if key == 'init':
            fields = {}
        elif key == 'end':
            if fields.get('audio.ins') in ('1','2') and fields.get('audio.outs') in ('1','2'):
                found.append(dict(path=str(path), name=fields['name'], label=fields['label'],
                                  uid=int(fields.get('uniqueId',0)), maker=fields.get('maker','')))
        else:
            fields[key] = value
    if not found:
        raise ValueError('No compatible mono or stereo effects found in ' + path.name)
    print(json.dumps(found))


if sys.argv[2] == 'scan':
    discover(Path(sys.argv[3]))
    sys.exit()

from PyQt5.QtWidgets import QApplication
from PyQt5.QtCore import QSocketNotifier, QTimer
import carla_backend as backend
from carla_backend_qt import CarlaHostQtDLL
from carla_widgets import PluginEdit

app = QApplication(['MicMash Rack'])
app.setQuitOnLastWindowClosed(False)
host = CarlaHostQtDLL(str(binary / 'libcarla_standalone2.so'), False)
host.set_engine_option(backend.ENGINE_OPTION_PROCESS_MODE, backend.ENGINE_PROCESS_MODE_CONTINUOUS_RACK, '')
host.set_engine_option(backend.ENGINE_OPTION_PATH_BINARIES, 0, str(binary))
host.set_engine_option(backend.ENGINE_OPTION_PATH_RESOURCES, 0, str(binary / 'resources'))
host.set_engine_option(backend.ENGINE_OPTION_PREFER_UI_BRIDGES, 1, '')
directory = Path(sys.argv[2])
directory.mkdir(parents=True, exist_ok=True)
# Avoid read-ahead hiding additional commands from QSocketNotifier.
control = os.fdopen(os.dup(sys.stdin.fileno()), 'rb', buffering=0)
slots = json.loads(control.readline())
lv2_dirs = {str(Path(s['path']).parent) for s in slots if s['path'].endswith('.lv2')}
if lv2_dirs:
    os.environ['LV2_PATH'] = ':'.join(sorted(lv2_dirs)) + ':' + os.environ.get(
        'LV2_PATH', f'{Path.home()}/.lv2:/usr/local/lib/lv2:/usr/lib/lv2:/usr/lib64/lv2')

editors = {}
if not host.engine_init('JACK', 'MicMash_Rack'):
    raise RuntimeError(host.get_last_error())


def state_file(slot):
    return directory / (slot['id'] + '.carxs')


def persist(ids=None):
    for index, slot in enumerate(slots):
        path = state_file(slot) if ids is None else directory / (ids[index] + ".carxs")
        temp = path.with_suffix('.tmp.carxs')
        if host.save_plugin_state(index, str(temp)):
            temp.replace(path)
        else:
            raise RuntimeError(slot["name"] + ": " + str(host.get_last_error()))


def mix(index, slot):
    host.set_active(index, not slot['bypass'])
    host.set_drywet(index, min(100, slot['mix']) / 100.0)


for i, slot in enumerate(slots):
    lv2 = slot['path'].endswith('.lv2')
    kind = backend.PLUGIN_LV2 if lv2 else backend.PLUGIN_VST3
    label = slot['label'].split('.lv2/', 1)[-1] if lv2 else slot['label']
    if not host.add_plugin(backend.BINARY_NATIVE, kind, slot['path'], None,
                           label, slot['uid'], None, backend.PLUGIN_OPTIONS_NULL):
        raise RuntimeError(slot['name'] + ': ' + host.get_last_error())
    if state_file(slot).is_file():
        if not host.load_plugin_state(i, str(state_file(slot))):
            raise RuntimeError(slot["name"] + ": could not restore plugin state")
    mix(i, slot)


def command():
    line = control.readline()
    if not line:
        app.quit()
        return
    request = json.loads(line)
    if 'slots' in request:
        for i, slot in enumerate(request['slots']):
            mix(i, slot)
        return
    if 'save' in request:
        reply = request.get("reply")
        try:
            persist(request.get("ids"))
            result = "ok"
        except Exception as error:
            result = str(error)
            print(result, file=sys.stderr)
        if reply and Path(reply).parent.is_dir():
            temp = Path(reply).with_suffix(".tmp")
            temp.write_text(result)
            temp.replace(reply)
        return
    index = request['index']
    if request['native'] and host.get_plugin_info(index)['hints'] & backend.PLUGIN_HAS_CUSTOM_UI:
        host.show_custom_ui(index, True)
    else:
        if index not in editors:
            editors[index] = PluginEdit(None, host, index)
        editor = editors[index]
        editor.show()
        editor.raise_()
        editor.activateWindow()


def connect_rack():
    # The two unconnected streams only exist while this rack is engaged.
    result = subprocess.run(['pw-link', '-l'], capture_output=True, text=True)
    if result.returncode:
        return
    connected = set()
    port = None
    for line in result.stdout.splitlines():
        if line and not line[0].isspace():
            port = line.strip()
        elif line.strip().startswith('|-> '):
            connected.add((port, line.strip()[4:]))
    for source, target in [
        ('linux_soundboard_rack_send:output_MONO', 'MicMash_Rack:audio-in1'),
        ('linux_soundboard_rack_send:output_MONO', 'MicMash_Rack:audio-in2'),
        ('MicMash_Rack:audio-out1', 'linux_soundboard_rack_return:input_MONO'),
    ]:
        if (source, target) not in connected:
            subprocess.run(['pw-link', source, target], capture_output=True)


routing = QTimer()
routing.timeout.connect(connect_rack)
routing.start(500)
watcher = QSocketNotifier(control.fileno(), QSocketNotifier.Read)
watcher.activated.connect(command)
timer = QTimer()
timer.timeout.connect(host.engine_idle)
timer.start(20)
print('MicMash rack ready', file=sys.stderr, flush=True)
app.exec_()
host.engine_close()
