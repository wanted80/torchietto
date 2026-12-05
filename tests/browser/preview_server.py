"""Start the real preview command on an OS-assigned port for integration tests."""
from contextlib import contextmanager
import subprocess


@contextmanager
def preview_server(binary, workspace):
    proc = subprocess.Popen([binary, "preview", "--port=0"], cwd=workspace,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        line = proc.stdout.readline().strip()
        if not line.startswith("Preview at http://"):
            raise AssertionError(f"Preview failed to start: {line} {proc.stderr.read()}")
        yield line.removeprefix("Preview at ")
    finally:
        proc.terminate()
        proc.communicate(timeout=6)
