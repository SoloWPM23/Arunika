# Tes keluar dari mode hemat daya Windows untuk proses sidecar.
import ctypes
import sys
from ctypes import wintypes

import pytest

from arunikaSidecar.main import disablePowerThrottling


# Setelah dipanggil, Windows mencatat proses ini dikendalikan sendiri dan tidak diperlambat.
@pytest.mark.skipif(sys.platform != "win32", reason="Windows only")
def testProcessLeavesPowerThrottling():
    assert disablePowerThrottling()
    state = (wintypes.ULONG * 3)(1, 0, 0)
    kernel32 = ctypes.WinDLL("kernel32")
    kernel32.GetCurrentProcess.restype = wintypes.HANDLE
    getInfo = kernel32.GetProcessInformation
    getInfo.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    assert getInfo(kernel32.GetCurrentProcess(), 4, state, ctypes.sizeof(state))
    assert state[1] & 1 and not state[2] & 1
