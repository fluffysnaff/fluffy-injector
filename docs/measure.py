"""Reproduce docs/measurements.md: python docs/measure.py path/to/fluffy_injector.exe

Builds a throwaway program and DLL with rustc in a temporary folder, then injects only into that program.
"""
import pathlib
import statistics
import subprocess
import sys
import tempfile
import time

HIDDEN = subprocess.CREATE_NO_WINDOW
RUNS = 30


def run(*args, cwd):
    return subprocess.run([str(arg) for arg in args], cwd=cwd, capture_output=True, text=True, creationflags=HIDDEN)


def build(cwd, *args):
    return run("rustc", "-O", *args, cwd=cwd)


def main():
    injector = pathlib.Path(sys.argv[1]).resolve()
    copies = pathlib.Path(tempfile.gettempdir()) / "fluffy-injector"
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        lab = pathlib.Path(folder)
        (lab / "demo_target.rs").write_text("fn main() { loop { std::thread::park() } }")
        (lab / "overlay.rs").write_text('#[no_mangle] pub extern "C" fn overlay() -> u32 { 1 }')
        build(lab, "demo_target.rs").check_returncode()
        build(lab, "--crate-type", "cdylib", "overlay.rs").check_returncode()

        def with_target(action):
            target = subprocess.Popen([lab / "demo_target.exe"], creationflags=HIDDEN)
            time.sleep(0.4)
            try:
                return action(target)
            finally:
                target.kill()
                target.wait()
                for copy in copies.glob(f"overlay-{target.pid}-*.dll"):
                    copy.unlink()

        def inject(target, flags):
            started = time.perf_counter()
            result = run(injector, *flags, target.pid, "overlay.dll", cwd=lab)
            elapsed = (time.perf_counter() - started) * 1000
            if result.returncode:
                sys.exit(f"injection failed: {result.stderr}")
            return elapsed

        def rebuild(target, flags):
            inject(target, flags)
            result = build(lab, "--crate-type", "cdylib", "overlay.rs")
            error = next((line.split("note: ")[-1].strip() for line in result.stderr.splitlines() if "LNK" in line), "")
            return f"rebuild exit code {result.returncode}, target running: {target.poll() is None}  {error}"

        for name, flags in (("plain", []), ("--copy", ["--copy"])):
            print(f"{name}: {with_target(lambda target: rebuild(target, flags))}")
            times = [with_target(lambda target: inject(target, flags)) for _ in range(RUNS)]
            print(f"{name}: {RUNS} runs, median {statistics.median(times):.1f} ms, "
                  f"min {min(times):.1f} ms, max {max(times):.1f} ms")


if __name__ == "__main__":
    main()
