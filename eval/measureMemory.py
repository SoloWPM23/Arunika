# Mengukur RAM Arunika (proses utama, WebView2, dan sidecar) sebagai private working set, sama dengan kolom Memory di Task Manager.
import ctypes
import sys
from ctypes import wintypes

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
psapi = ctypes.WinDLL("psapi")


# Entri proses dari snapshot Toolhelp.
class processEntry(ctypes.Structure):
    _fields_ = [
        ("dwSize", wintypes.DWORD),
        ("cntUsage", wintypes.DWORD),
        ("th32ProcessID", wintypes.DWORD),
        ("th32DefaultHeapID", ctypes.c_size_t),
        ("th32ModuleID", wintypes.DWORD),
        ("cntThreads", wintypes.DWORD),
        ("th32ParentProcessID", wintypes.DWORD),
        ("pcPriClassBase", ctypes.c_long),
        ("dwFlags", wintypes.DWORD),
        ("szExeFile", ctypes.c_char * 260),
    ]


# Penghitung memori proses termasuk private working set.
class memoryCounters(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD)] + [(name, ctypes.c_size_t) for name in (
        "PeakWorkingSetSize", "WorkingSetSize", "QuotaPeakPagedPoolUsage",
        "QuotaPagedPoolUsage", "QuotaPeakNonPagedPoolUsage", "QuotaNonPagedPoolUsage", "PagefileUsage",
        "PeakPagefileUsage", "PrivateUsage", "PrivateWorkingSetSize", "SharedCommitUsage",
    )]


# Membaca semua proses sebagai daftar (pid, parent, nama).
def processes():
    snapshot = kernel32.CreateToolhelp32Snapshot(2, 0)
    entry = processEntry(dwSize=ctypes.sizeof(processEntry))
    found = []
    ok = kernel32.Process32First(snapshot, ctypes.byref(entry))
    while ok:
        found.append((entry.th32ProcessID, entry.th32ParentProcessID, entry.szExeFile.decode(errors="replace")))
        ok = kernel32.Process32Next(snapshot, ctypes.byref(entry))
    kernel32.CloseHandle(snapshot)
    return found


# Private working set satu proses dalam byte; berhenti jika proses tidak bisa dibaca agar total tidak terlalu kecil.
def privateWorkingSet(pid, name):
    kernel32.OpenProcess.restype = wintypes.HANDLE
    handle = kernel32.OpenProcess(0x1000 | 0x0010, False, pid)
    counters = memoryCounters(cb=ctypes.sizeof(memoryCounters))
    psapi.GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD]
    if not handle or not psapi.GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb):
        sys.exit(f"cannot read the memory of {name} (pid {pid}); the total would be too small")
    kernel32.CloseHandle(wintypes.HANDLE(handle))
    return counters.PrivateWorkingSetSize


# Proses arunika.exe beserta semua turunannya.
def arunikaTree():
    table = processes()
    roots = [pid for pid, _, name in table if name.lower() == "arunika.exe"]
    tree, frontier = set(roots), list(roots)
    while frontier:
        parent = frontier.pop()
        for pid, ppid, _ in table:
            if ppid == parent and pid not in tree:
                tree.add(pid)
                frontier.append(pid)
    return [(pid, name) for pid, _, name in table if pid in tree]


tree = arunikaTree()
if not tree:
    sys.exit("arunika.exe is not running")
byName = {}
for pid, name in tree:
    byName[name] = byName.get(name, 0) + privateWorkingSet(pid, name)
total = sum(byName.values())
for name, size in sorted(byName.items(), key=lambda item: -item[1]):
    print(f"{name}: {size / 2**20:.0f} MB")
print(f"total: {total / 2**20:.0f} MB")
