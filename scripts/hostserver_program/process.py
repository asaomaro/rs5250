"""Own a single native probe and its pipes with finite memory and cleanup.

child05 D15: Windows uses a private kill-on-close Job Object before stdin is
written. POSIX uses a new session. A trusted probe reads all stdin before any
network action; this controller is not a sandbox for arbitrary executables.
"""
import ctypes
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import threading
import time

from .contract import OUTPUT_LIMIT
STDERR_LIMIT = 4096
TEARDOWN_SECONDS = 3


class ProcessSetup(Exception):
    """Fixed internal classification; never retain OS paths or error text."""


class _WindowsJob:
    """Use documented pointer-width Win32 structs, with no global job name or inherited handle.

    Facts: Microsoft JOBOBJECT_EXTENDED_LIMIT_INFORMATION, SetInformationJobObject
    class9, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE0x2000; see child05 D15 primary URLs.
    """
    def __init__(self):
        from ctypes import wintypes as w
        class Basic(ctypes.Structure):
            _fields_ = [("process_time", ctypes.c_int64), ("job_time", ctypes.c_int64),
                        ("flags", w.DWORD), ("minimum", ctypes.c_size_t),
                        ("maximum", ctypes.c_size_t), ("active", w.DWORD),
                        ("affinity", ctypes.c_size_t), ("priority", w.DWORD),
                        ("scheduling", w.DWORD)]
        class Io(ctypes.Structure):
            _fields_ = [(name, ctypes.c_uint64) for name in
                        ("read_ops", "write_ops", "other_ops", "read_bytes", "write_bytes", "other_bytes")]
        class Extended(ctypes.Structure):
            _fields_ = [("basic", Basic), ("io", Io), ("process_memory", ctypes.c_size_t),
                        ("job_memory", ctypes.c_size_t), ("peak_process", ctypes.c_size_t),
                        ("peak_job", ctypes.c_size_t)]
        self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        signatures = {
            "CreateJobObjectW": ([ctypes.c_void_p, w.LPCWSTR], w.HANDLE),
            "SetInformationJobObject": ([w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD], w.BOOL),
            "AssignProcessToJobObject": ([w.HANDLE, w.HANDLE], w.BOOL),
            "OpenProcess": ([w.DWORD, w.BOOL, w.DWORD], w.HANDLE),
            "CloseHandle": ([w.HANDLE], w.BOOL),
        }
        for name, (args, result) in signatures.items():
            fn = getattr(self.kernel, name)
            fn.argtypes, fn.restype = args, result
        self.handle = self.kernel.CreateJobObjectW(None, None)
        if not self.handle:
            raise ProcessSetup("process_setup")
        limits = Extended()
        limits.basic.flags = 0x2000
        if not self.kernel.SetInformationJobObject(self.handle, 9, ctypes.byref(limits), ctypes.sizeof(limits)):
            self.close()
            raise ProcessSetup("process_setup")

    def assign(self, pid):
        """Popen still owns the child process; do not use CPython's private process handle."""
        process = self.kernel.OpenProcess(0x0100 | 0x0001, False, pid)
        if not process:
            raise ProcessSetup("process_setup")
        try:
            if not self.kernel.AssignProcessToJobObject(self.handle, process):
                raise ProcessSetup("process_setup")
        finally:
            self.kernel.CloseHandle(process)

    def close(self):
        """Closing the sole job handle also terminates inherited members, including pipe holders."""
        handle, self.handle = self.handle, None
        return not handle or bool(self.kernel.CloseHandle(handle))


class _Drain:
    """Retain at most limit+1 bytes while draining both pipes independently."""
    def __init__(self, pipe, limit, overflow):
        self.data = bytearray()
        self.done = threading.Event()
        self.failed = False
        self.thread = threading.Thread(target=self._read, args=(pipe, limit, overflow), daemon=True)
        self.thread.start()

    def _read(self, pipe, limit, overflow):
        try:
            while chunk := os.read(pipe.fileno(), 8192):
                retain = min(len(chunk), max(0, limit + 1 - len(self.data)))
                self.data.extend(chunk[:retain])
                if len(self.data) > limit:
                    overflow.set()
        except Exception:
            self.failed = True
        finally:
            try:
                pipe.close()
            except (OSError, ValueError):
                self.failed = True
            self.done.set()


class _Writer:
    """EOF is mandatory: native admission must finish before runtime or network activity."""
    def __init__(self, pipe, payload):
        self.done = threading.Event()
        self.failed = False
        self.thread = threading.Thread(target=self._write, args=(pipe, payload), daemon=True)
        self.thread.start()

    def _write(self, pipe, payload):
        try:
            remaining = memoryview(payload)
            while remaining:
                count = pipe.write(remaining[:8192])
                if not count:
                    raise OSError()
                remaining = remaining[count:]
        except Exception:
            self.failed = True
        finally:
            try:
                pipe.close()
            except (OSError, ValueError):
                self.failed = True
            self.done.set()


def _stop(process, job):
    """Stop only this invocation's private group/job, then reap its direct child with a finite grace."""
    good = True
    if job is not None:
        good = job.close()
    else:
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        except OSError:
            good = False
    if process.poll() is None:
        try:
            process.kill()
        except OSError:
            good = False
    try:
        process.wait(timeout=TEARDOWN_SECONDS)
    except subprocess.TimeoutExpired:
        good = False
    return good and process.returncode is not None


def execute(argv, payload, timeout_ms, *, output_limit=OUTPUT_LIMIT, stderr_limit=STDERR_LIMIT):
    """Return bounded private buffers, never print them; validate before publication.

    Popen and OS setup cannot be immediately preempted. The monotonic deadline
    includes them; cleanup has a separate finite grace. Use native OS Python,
    so a Windows relay cannot outlive a WSL kill.
    """
    if not 1 <= output_limit <= OUTPUT_LIMIT or not 1 <= stderr_limit <= STDERR_LIMIT:
        raise ValueError("output_limit")
    began = time.monotonic()
    process = job = writer = None
    drains = []
    reason = None
    stopped = True
    code = None
    output, error = bytearray(), bytearray()
    try:
        with tempfile.TemporaryDirectory(prefix="ts5250-program-harness-") as directory:
            try:
                env = {key: os.environ[key] for key in ("SYSTEMROOT", "WINDIR") if key in os.environ}
                env["PATH"] = str(Path(directory) / "no-tools")
                if os.name == "nt":
                    job = _WindowsJob()
                process = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                           stderr=subprocess.PIPE, bufsize=0, env=env, cwd=directory,
                                           start_new_session=os.name != "nt")
                if job is not None:
                    # The known probe is blocked on stdin until assignment completes.
                    job.assign(process.pid)
                overflow = threading.Event()
                drains.append(_Drain(process.stdout, output_limit, overflow))
                drains.append(_Drain(process.stderr, stderr_limit, overflow))
                writer = _Writer(process.stdin, payload)
                deadline = began + timeout_ms / 1000
                while True:
                    if overflow.is_set():
                        reason = "output_limit"
                        break
                    if time.monotonic() >= deadline:
                        reason = "deadline"
                        break
                    if process.poll() is not None:
                        break
                    time.sleep(.002)
            except (OSError, ValueError, ProcessSetup):
                reason = "process_setup"
            except KeyboardInterrupt:
                reason = "interrupted"
            finally:
                if process is not None:
                    stopped = _stop(process, job)
                    code = process.returncode
                    job = None
                    workers = ([writer] if writer else []) + drains
                    end = time.monotonic() + TEARDOWN_SECONDS
                    for worker in workers:
                        worker.thread.join(timeout=max(0, end - time.monotonic()))
                    if not stopped or any(not worker.done.is_set() for worker in workers):
                        reason = "teardown_failed"
                    elif any(worker.failed for worker in workers):
                        reason = reason or "process_io"
                    if drains:
                        output, error = (drain.data for drain in drains)
                        if len(output) > output_limit or len(error) > stderr_limit:
                            reason = reason or "output_limit"
                    # Setup can fail before a worker takes ownership of its pipe.
                    if not writer:
                        process.stdin.close()
                    if not drains:
                        process.stdout.close()
                        process.stderr.close()
                if job is not None:
                    if not job.close():
                        reason = "teardown_failed"
                    job = None
                if next(Path(directory).iterdir(), None) is not None:
                    reason = reason or "files_written"
    except OSError:
        reason = reason or "process_setup"
    return {"reason": reason, "exit_code": code, "child_stopped": stopped,
            "stdout": output, "stderr": error}
