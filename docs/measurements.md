# Measurements

Measured on December 26, 2026 with the released v0.5.1 `fluffy_injector.exe` (SHA-256 `91cf1171f3491f9dd40cac44fea71b6c667f9eabe0828cfad6e3ad1d2f908837`) on Windows 11 Pro build 26300 and an AMD Ryzen 9 9950X.

[`measure.py`](measure.py) builds a small program and a 113 KB Rust DLL, injects the DLL into that program, and rebuilds the DLL while it is loaded. Run it yourself with Python and Rust with the MSVC build tools:

```powershell
python docs\measure.py path\to\fluffy_injector.exe
```

## Rebuild while the DLL is loaded

| Injection | Result of the rebuild | Program |
| --- | --- | --- |
| Plain | `LINK : fatal error LNK1104: cannot open file 'overlay.dll'` | Still running |
| `--copy` | Exit code 0 | Still running |

## Time for one command

Wall time from starting `fluffy_injector.exe` until it exits, with the process ID as the target. Each run uses a new target process.

| Injection | Runs | Median | Minimum | Maximum |
| --- | --- | --- | --- | --- |
| Plain | 30 | 13.1 ms | 11.7 ms | 16.2 ms |
| `--copy` | 30 | 29.9 ms | 27.4 ms | 45.0 ms |

A DLL that does more work when it loads takes longer, because the command waits for `LoadLibraryW` to return.
