# Command line

```text
fluffy_injector [options] <pid|process> <dll>...
```

With no arguments, `fluffy_injector.exe` opens the desktop app. If the app is already open, its window comes to the front. With arguments, it runs in the calling terminal, prints its output there, and returns an exit code. It never creates a console window.

The command works from a new terminal after an install that adds it to PATH. Otherwise, use the full path to `fluffy_injector.exe`.

## Wait for the result

Fluffy Injector is a Windows GUI program. PowerShell and an interactive Command Prompt do not wait for GUI programs, so output can appear after the prompt and the exit code is not set.

In PowerShell, pipe the output. PowerShell then waits and sets `$LASTEXITCODE`:

```powershell
fluffy_injector --copy notepad.exe C:\hooks.dll | Out-Host
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
```

At an interactive Command Prompt, use `start /wait`:

```bat
start "" /wait /b fluffy_injector --copy notepad.exe C:\hooks.dll
```

Batch files (`.cmd` and `.bat`) wait without any change and set `%ERRORLEVEL%`.

## Arguments

- **Process:** a process ID (PID) if it is all digits. Otherwise it is a process name. Case is ignored and `.exe` is optional.
- **DLLs:** one or more paths. Relative paths start from your current directory, not from the target's directory.

Options can come before or after the process.

| Option | Meaning |
| --- | --- |
| `-c`, `--copy` | Inject a temporary copy so the original DLL stays free to rebuild. |
| `-r`, `--random` | Give that copy a random file name. Implies `--copy`. |
| `-m`, `--method <m>` | Injection method: `standard` (default), `nt`, `hijack`, `apc`, `ldr`, or `manualmap`. |
| `--manual-map` | Shorthand for `--method manualmap`. |
| `--erase-header` | After a manual map, zero the mapped PE headers in the target (cloaking). Ignored by the other methods. |
| `-n`, `--name`, `-p`, `--pid` | Optional labels before the process name or PID. |
| `-h`, `--help` | Print usage and exit. Use it as the first argument. |

## Methods

| Method | What it does |
| --- | --- |
| `standard` | `CreateRemoteThread` calls `LoadLibraryW`. Simple and compatible; the default. |
| `nt` | `NtCreateThreadEx` calls `LoadLibraryW`. Skips the `CreateRemoteThread` shim and the thread-creation callback that some protections watch. |
| `hijack` | Suspends one existing target thread, redirects it through a stub that calls `LoadLibraryW`, then resumes it where it was. Creates no new thread. |
| `apc` | Queues a user-mode APC to every target thread that calls `LoadLibraryW`. It runs when a thread next enters an alertable wait, so a busy target with no alertable wait may not load the DLL. |
| `ldr` | A stub calls `ntdll!LdrLoadDll` directly instead of `kernel32!LoadLibraryW`. |
| `manualmap` | Builds and relocates the image here, resolves its imports, then runs it in the target without the Windows loader. The module is left out of the target's loader lists, and the DLL file is never handed to the loader, so it is never locked. |

All methods load 64-bit DLLs into 64-bit targets only; a 32-bit target is rejected with a clear error.

The `standard`, `nt`, `hijack`, `apc`, and `ldr` methods use the Windows loader, so they honor `--copy` and `--random` and resolve imports in the target normally.

Manual map resolves imports from this process. That is correct for forwarded exports and every shared system DLL. A non-system dependency that the target relocates to a different address than this injector is not supported; use `standard` for such a DLL. Manual map ignores `--copy` and `--random`. Add `--erase-header` to zero the mapped PE headers after the entry point runs, leaving less for a header scan to find.

## Temporary copies

`--copy` and `--random` place the copy in `%TEMP%luffy-injector`. After injection, Fluffy Injector tries to delete it. Windows does not allow this while the target has the copy loaded, so a successful injection normally also prints `warning: Could not remove temp DLL`. The warning does not change the exit code. You can delete the copy after the target closes.

If the load does not finish within 30 seconds, the command fails and keeps the copy, because the target can still be loading it.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Every DLL is loaded, or was already loaded. Also returned by `--help`. |
| `1` | Injection failed, or a DLL file is missing. |
| `2` | Bad arguments, process not found, or several processes share the name. |

When several processes share a name, the command lists their PIDs. Run it again with one of them.

A DLL whose file name is already loaded in the target counts as success and is not loaded again. With `--copy` or `--random`, the file name differs, so the DLL is loaded as a new image.
