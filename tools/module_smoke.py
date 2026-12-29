"""Exercise a separate copy of the native CLI, never the user's modules."""
import pathlib
import shutil
import subprocess
import sys
import tempfile
import zipfile

with tempfile.TemporaryDirectory() as directory:
    root = pathlib.Path(directory)
    exe = shutil.copy2(sys.argv[1], root)
    archive = root / 'sample.zip'

    def run(*args, ok=True):
        proc = subprocess.run([exe, '--module', *args], capture_output=True, text=True)
        assert proc.returncode == (0 if ok else 2), (args, proc)
        return proc.stdout

    def pack(name, value):
        with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as z:
            z.writestr('module.prop', 'id=demo\nname=Demo')
            z.writestr('system/media/sample.txt', 'demo')
            z.writestr(name, value)

    for name, value in [('service.sh', 'exit'), ('../outside', ''), ('system.prop','ro.example=no'),
                        ('zygisk/test.so',''), ('system.prop','debug.a=1\ndebug.a=2')]:
        pack(name, value)
        run('install', archive, ok=False)
        assert not (root / 'modules/mod-demo').exists()
    pack('system.prop','debug.example=yes')
    run('check', archive)
    assert not (root / 'modules/mod-demo').exists()
    run('install', archive)
    run('install', archive, ok=False)
    module = root / 'modules/mod-demo'
    assert (module / '0').read_text() == 'demo'
    assert (module / 'props').read_text() == 'debug.example=yes'
    run('disable','demo')
    assert (module / 'disable').exists()
    run('enable','demo')
    assert not (module / 'disable').exists()
    run('uninstall','../demo',ok=False)
    run('uninstall','demo')
    assert not module.exists()
    assert not (root / 'outside').exists()
