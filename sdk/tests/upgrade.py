"""Load the standalone Rust browser host, exercise actual exports, print aggregates."""
import ctypes as c
import hashlib
import json
from pathlib import Path
import re
from statistics import median
import subprocess
import sys
import time

SDK = Path(__file__).resolve().parents[1]
HEADER = "bb80b16ec763ca7f92884c6e69e25112f3b907ef4b7c184bd26af625d387bfc2"


def peak_mib():
    if sys.platform != "win32":
        import resource
        peak = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
        return peak / (1024**2 if sys.platform == "darwin" else 1024)
    # PROCESS_MEMORY_COUNTERS on the supported Windows targets.
    class Counters(c.Structure):
        _fields_ = [("size", c.c_uint32), ("faults", c.c_uint32),
                    ("peak", c.c_size_t), ("rest", c.c_size_t * 7)]
    stats = Counters()
    stats.size = c.sizeof(stats)
    if not c.windll.psapi.GetProcessMemoryInfo(c.c_void_p(-1), c.byref(stats), stats.size):
        raise c.WinError()
    return stats.peak / 1024**2


def measure(path):
    start = time.perf_counter()
    lib = c.CDLL(str(path))
    lib.probe_install.restype = None
    lib.probe_install()
    startup = time.perf_counter() - start
    header = (SDK / "chromium/lorica_sdk.h").read_text(encoding="utf-8")
    if hashlib.sha256(header.encode()).hexdigest() != HEADER:
        raise RuntimeError("Review ABI changes with the independent browser host")
    for symbol in re.findall(r"\b(lorica_\w+)\s*\(", header):
        getattr(lib, symbol)

    match = lib.lorica_matches
    match.argtypes = [c.c_char_p] * 4 + [c.c_bool] * 2
    match.restype = c.c_uint8

    def request(host, ads=True, trackers=True):
        return match(host, b"https://shop.test/", b"script", b"GET", ads, trackers)

    ad, tracker = b"https://ads1.test/a", b"https://track1.test/p"
    for ads in [False, True]:
        for trackers in [False, True]:
            if (request(ad, ads, trackers), request(tracker, ads, trackers)) != (int(ads), 2 * trackers):
                raise RuntimeError("inconsistent category policy")

    canvas = lib.lorica_canvas_read
    canvas.argtypes = [c.c_uint64, c.c_void_p] + [c.c_size_t] * 4 + [c.c_uint8]
    canvas.restype = c.c_bool
    frame = (c.c_uint8 * (64 * 64 * 4))()
    if canvas(1, frame, len(frame) - 1, 64, 64, 256, 0):
        raise RuntimeError("invalid frame accepted")
    samples = []
    pixels = bytes([255, 255, 2, 255]) * 4096
    for _ in range(21):
        c.memmove(frame, pixels, len(frame))
        start = time.perf_counter()
        ok = canvas(2, frame, len(frame), 64, 64, 256, 0)
        samples.append(time.perf_counter() - start)
        if not ok or frame[2] != 1:
            raise RuntimeError("canvas output mismatch")

    start = time.perf_counter()
    for _ in range(1000):
        if request(ad) != 1 or request(tracker) != 2:
            raise RuntimeError("matcher result drift")
    elapsed = time.perf_counter() - start

    cpu = time.process_time()
    for _ in range(10000):
        if request(ad, False, False):
            raise RuntimeError("disabled path blocked")
    disabled = time.process_time() - cpu

    lib.probe_update.restype = c.c_bool
    start = time.perf_counter()
    if not lib.probe_update() or request(tracker) or request(b"https://updated1.test/p") != 2:
        raise RuntimeError("signed update failed")
    update = time.perf_counter() - start
    return dict(start_ms=startup*1000, request_us=elapsed*500, peak_mib=peak_mib(),
                frame_ms=median(samples)*1000, disabled_cpu_ms=disabled*1000, update_ms=update*1000)


if __name__ == "__main__":
    if len(sys.argv) == 2:
        print(json.dumps(measure(Path(sys.argv[1]))))
    else:
        info = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--manifest-path", str(SDK / "Cargo.toml"),
             "--locked", "--format-version", "1"]))
        for name in ("lorica", "lorica-sdk"):
            copies = [p["version"] for p in info["packages"] if p["name"] == name]
            if copies != ["0.1.0"]:
                raise RuntimeError(f"duplicate or incompatible {name} {copies}")
        file = {"win32": "probe.dll", "darwin": "libprobe.dylib", "linux": "libprobe.so"}[sys.platform]
        host = Path(info["target_directory"]) / "debug/examples" / file
        runs = []
        for _ in range(3):
            result = subprocess.check_output([sys.executable, __file__, str(host)], timeout=30)
            runs.append(json.loads(result))
        limits = dict(start_ms=100, request_us=180, peak_mib=150,
                      frame_ms=6, disabled_cpu_ms=80, update_ms=180)
        observed = {k: median(r[k] for r in runs) for k in limits}
        observed["cold_ms"] = runs[0]["start_ms"]
        limits["cold_ms"] = 3000
        print(json.dumps(observed, sort_keys=True))
        for metric, limit in limits.items():
            if not 0 <= observed[metric] <= limit:
                raise RuntimeError(f"{metric} exceeded {limit}")
