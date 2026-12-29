"""Exercise the Win32 manager with an isolated binary and a harmless ZIP."""
import ctypes as c
from ctypes import wintypes as w
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

user = c.WinDLL("user32", use_last_error=True)
user.FindWindowW.argtypes = (w.LPCWSTR, w.LPCWSTR)
user.FindWindowW.restype = w.HWND
user.GetDlgItem.argtypes = (w.HWND, c.c_int)
user.GetDlgItem.restype = w.HWND
user.SendMessageW.argtypes = (w.HWND, w.UINT, w.WPARAM, w.LPARAM)
user.SendMessageW.restype = c.c_ssize_t
user.PostMessageW.argtypes = user.SendMessageW.argtypes
user.GetWindowTextW.argtypes = (w.HWND, w.LPWSTR, c.c_int)

def wait_for(predicate):
    for _ in range(100):
        value = predicate()
        if value:
            return value
        time.sleep(.1)
    raise AssertionError("manager did not reach the expected state")

def label(hwnd):
    buf = c.create_unicode_buffer(512)
    user.GetWindowTextW(hwnd, buf, len(buf))
    return buf.value

with tempfile.TemporaryDirectory() as directory:
    root = pathlib.Path(directory)
    exe = shutil.copy2(sys.argv[1], root)
    archive = root / 'example.zip'
    with zipfile.ZipFile(archive, 'w') as z:
        z.writestr('module.prop','id=ui_test')
        z.writestr('system.prop','debug.test=1')
    subprocess.run([exe,'--module','install',archive],check=True)
    flag = root / 'modules/mod-ui_test/disable'
    child = subprocess.Popen([exe,'--module-ui'])
    try:
        window = wait_for(lambda: user.FindWindowW('TinyDroidModuleManager', None))
        button = wait_for(lambda: user.GetDlgItem(window,103))
        wait_for(lambda: label(button) == 'Disable')
        assert user.SendMessageW(user.GetDlgItem(window,101),0x18b,0,0) == 1
        for disabled in [True,False]:
            assert user.PostMessageW(button,0xf5,0,0)
            wait_for(lambda: flag.exists() == disabled and label(button) == ('Enable' if disabled else 'Disable'))
        user.PostMessageW(window,0x10,0,0)
        assert child.wait(timeout=10) == 0
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
