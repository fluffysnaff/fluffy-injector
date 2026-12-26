use anyhow::{bail, Context, Result};
use std::ffi::{c_void, CString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::{s, Owned, PCSTR};
use windows::Win32::Foundation::{HANDLE, PAPCFUNC, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Diagnostics::Debug::{
    GetThreadContext, SetThreadContext, CONTEXT, CONTEXT_FLAGS,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows::Win32::System::SystemInformation::{IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_UNKNOWN};
use windows::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, IsWow64Process2, OpenThread, QueueUserAPC, ResumeThread,
    SuspendThread, WaitForSingleObject, LPTHREAD_START_ROUTINE, PROCESS_CREATE_THREAD,
    PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
    THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME,
};
use wraith::manipulation::remote::{
    find_remote_module, ProcessAccess, RemoteAllocation, RemoteProcess,
};

use crate::models::InjectionMethod;

const MODULE_POLL_TIMEOUT: Duration = Duration::from_secs(10);
const MODULE_POLL_STEP: Duration = Duration::from_millis(20);

pub(crate) const INJECTION_TIMEOUT_MS: u32 = 30_000;
pub(crate) const INJECTION_ACCESS: u32 = PROCESS_CREATE_THREAD.0
    | PROCESS_QUERY_INFORMATION.0
    | PROCESS_VM_OPERATION.0
    | PROCESS_VM_READ.0
    | PROCESS_VM_WRITE.0;

pub(crate) fn inject_dll(
    process_id: u32,
    dll_path: impl AsRef<Path>,
    method: InjectionMethod,
    copy_on_inject: bool,
    randomize_name: bool,
    erase_header: bool,
) -> (Result<()>, Option<String>) {
    let dll_path = dll_path.as_ref();
    if method == InjectionMethod::ManualMap {
        // Manual mapping reads the file into memory and never hands it to the OS
        // loader, so the source is never locked and a temp copy buys nothing.
        return (crate::core::manual_map::inject(process_id, dll_path, erase_header), None);
    }
    let mut owned_copy = None;
    let mut load_may_be_pending = false;
    let result = (|| {
        if copy_on_inject {
            create_injection_copy(process_id, dll_path, randomize_name, &mut owned_copy)?;
        }
        inject_via_loader(
            process_id,
            owned_copy.as_deref().unwrap_or(dll_path),
            method,
            &mut load_may_be_pending,
        )
    })();
    let cleanup_warning = owned_copy.and_then(|path| {
        if load_may_be_pending {
            return Some(format!(
                "Kept temp DLL {} because loading may still be in progress.",
                path.display()
            ));
        }
        match fs::remove_file(&path) {
            Ok(()) => None,
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => Some(format!(
                "Could not remove temp DLL {}: {error}",
                path.display()
            )),
        }
    });
    (result, cleanup_warning)
}

fn create_injection_copy(
    process_id: u32,
    source: &Path,
    randomize_name: bool,
    owned_copy: &mut Option<PathBuf>,
) -> Result<()> {
    if !source.is_file() {
        bail!("DLL does not exist: {}", source.display());
    }

    let dir = std::env::temp_dir().join("fluffy-injector");
    fs::create_dir_all(&dir).context("Failed to create temp DLL directory")?;

    let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("dll");
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("dll");
    let copy_stem = if randomize_name {
        format!("{:032x}", std::random::random::<u128>(..))
    } else {
        let id = std::random::random::<u64>(..);
        format!("{stem}-{process_id}-{id}")
    };
    let mut source = File::open(source).context("Failed to open original DLL")?;
    let dest = dir.join(format!("{copy_stem}.{ext}"));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest)
        .context("Failed to create temp DLL copy")?;
    *owned_copy = Some(dest);
    io::copy(&mut source, &mut file).context("Failed to copy DLL for injection")?;
    Ok(())
}

/// Open the target with injection rights and reject 32-bit processes up front,
/// so a method never half-runs against an unsupported target.
pub(crate) fn open_target(process_id: u32) -> Result<RemoteProcess> {
    let process = RemoteProcess::open(process_id, ProcessAccess::custom(INJECTION_ACCESS))
        .context("Failed to open target process")?;
    let handle = HANDLE(process.handle() as *mut c_void);
    let mut machine = IMAGE_FILE_MACHINE(0);
    unsafe { IsWow64Process2(handle, &mut machine, None) }
        .context("Failed to query target architecture")?;
    if machine != IMAGE_FILE_MACHINE_UNKNOWN {
        bail!("Target is a 32-bit process; Fluffy Injector supports 64-bit targets only");
    }
    Ok(process)
}

fn inject_via_loader(
    process_id: u32,
    dll_path: &Path,
    method: InjectionMethod,
    load_may_be_pending: &mut bool,
) -> Result<()> {
    let process = open_target(process_id)?;
    if dll_already_mapped(&process, dll_path) {
        return Ok(());
    }
    match method {
        InjectionMethod::Standard => load_via_thread(&process, dll_path, false, load_may_be_pending),
        InjectionMethod::NtCreateThreadEx => {
            load_via_thread(&process, dll_path, true, load_may_be_pending)
        }
        InjectionMethod::LdrLoadDll => load_via_ldr(&process, dll_path),
        InjectionMethod::ThreadHijack => load_via_hijack(&process, process_id, dll_path),
        InjectionMethod::QueueUserApc => load_via_apc(&process, process_id, dll_path),
        InjectionMethod::ManualMap => unreachable!("manual map is dispatched earlier"),
    }
}

fn load_via_thread(
    process: &RemoteProcess,
    dll_path: &Path,
    use_nt: bool,
    load_may_be_pending: &mut bool,
) -> Result<()> {
    let path_memory = write_dll_path(process, dll_path)?;
    let load_library = remote_load_library_address(process)?;
    let thread = create_load_library_thread(process, load_library, path_memory.base(), use_nt)?;
    if let Err(error) = wait_for_load(*thread, path_memory) {
        *load_may_be_pending = true;
        return Err(error);
    }
    ensure_load_succeeded(*thread)
}

fn dll_already_mapped(process: &RemoteProcess, dll_path: &Path) -> bool {
    dll_path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| find_remote_module(process, name).is_ok())
}

fn write_dll_path(process: &RemoteProcess, dll_path: &Path) -> Result<RemoteAllocation> {
    let path_bytes: Vec<u8> = dll_path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .flat_map(u16::to_ne_bytes)
        .collect();
    let path_memory = process
        .allocate_rw(path_bytes.len())
        .context("Failed to allocate the DLL path in the target process")?;
    let written = process
        .write(path_memory.base(), &path_bytes)
        .context("Failed to write the DLL path to the target process")?;
    if written != path_bytes.len() {
        bail!(
            "Only {written}/{} DLL path bytes were written",
            path_bytes.len()
        );
    }
    Ok(path_memory)
}

fn create_load_library_thread(
    process: &RemoteProcess,
    load_library: usize,
    path_address: usize,
    use_nt: bool,
) -> Result<Owned<HANDLE>> {
    let process = HANDLE(process.handle() as *mut c_void);
    if use_nt {
        nt_create_thread(process, load_library, path_address)
    } else {
        create_remote_thread(process, load_library, path_address)
    }
}

/// Start a thread in `process` at `start` with one argument, via the documented
/// `CreateRemoteThread`.
pub(crate) fn create_remote_thread(
    process: HANDLE,
    start: usize,
    argument: usize,
) -> Result<Owned<HANDLE>> {
    let start_routine = unsafe { std::mem::transmute::<usize, LPTHREAD_START_ROUTINE>(start) };
    let thread = unsafe {
        Owned::new(CreateRemoteThread(
            process,
            None,
            0,
            start_routine,
            Some(argument as *mut c_void),
            0,
            None,
        )?)
    };
    Ok(thread)
}

/// Start a thread via `ntdll!NtCreateThreadEx`. This skips the `CreateRemoteThread`
/// shim and the thread-creation callback it triggers, which some protections watch.
pub(crate) fn nt_create_thread(
    process: HANDLE,
    start: usize,
    argument: usize,
) -> Result<Owned<HANDLE>> {
    type NtCreateThreadEx = unsafe extern "system" fn(
        *mut HANDLE,   // ThreadHandle
        u32,           // DesiredAccess
        *const c_void, // ObjectAttributes
        HANDLE,        // ProcessHandle
        *const c_void, // StartRoutine
        *const c_void, // Argument
        u32,           // CreateFlags
        usize,         // ZeroBits
        usize,         // StackSize
        usize,         // MaximumStackSize
        *const c_void, // AttributeList
    ) -> i32;
    const THREAD_ALL_ACCESS: u32 = 0x1F_FFFF;

    let ntdll = unsafe { GetModuleHandleA(s!("ntdll.dll")) }.context("Failed to locate ntdll.dll")?;
    let proc = unsafe { GetProcAddress(ntdll, s!("NtCreateThreadEx")) }
        .context("Failed to locate NtCreateThreadEx")?;
    let create: NtCreateThreadEx = unsafe { std::mem::transmute(proc) };

    let mut handle = HANDLE::default();
    let status = unsafe {
        create(
            &mut handle,
            THREAD_ALL_ACCESS,
            std::ptr::null(),
            process,
            start as *const c_void,
            argument as *const c_void,
            0,
            0,
            0,
            0,
            std::ptr::null(),
        )
    };
    if status < 0 {
        bail!("NtCreateThreadEx failed with status {:#010x}", status as u32);
    }
    Ok(unsafe { Owned::new(handle) })
}

fn wait_for_load(thread: HANDLE, path_memory: RemoteAllocation) -> Result<()> {
    match unsafe { WaitForSingleObject(thread, INJECTION_TIMEOUT_MS) } {
        WAIT_OBJECT_0 => Ok(()),
        WAIT_TIMEOUT => {
            path_memory.leak();
            bail!("Timed out waiting for LoadLibraryW")
        }
        status => {
            path_memory.leak();
            bail!("Waiting for LoadLibraryW failed with status {}", status.0)
        }
    }
}

fn ensure_load_succeeded(thread: HANDLE) -> Result<()> {
    let mut result = 0;
    unsafe { GetExitCodeThread(thread, &mut result) }
        .context("Failed to read LoadLibraryW result")?;
    if result == 0 {
        bail!("LoadLibraryW rejected the DLL");
    }
    Ok(())
}

fn remote_load_library_address(process: &RemoteProcess) -> Result<usize> {
    remote_export_address(process, "kernel32.dll", "LoadLibraryW")
}

/// Address of `module!func` in the target. A module keeps one base across every
/// process in a boot session, so we take the local export's offset within its
/// module and add it to the module's base in the target.
fn remote_export_address(process: &RemoteProcess, module: &str, func: &str) -> Result<usize> {
    let module_c = CString::new(module).context("Module name is not valid")?;
    let func_c = CString::new(func).context("Export name is not valid")?;
    let local_module = unsafe { GetModuleHandleA(PCSTR(module_c.as_ptr().cast())) }
        .with_context(|| format!("Failed to locate local {module}"))?;
    let local_export = unsafe { GetProcAddress(local_module, PCSTR(func_c.as_ptr().cast())) }
        .with_context(|| format!("Failed to locate local {func}"))? as usize;
    let local_base = local_module.0 as usize;
    let offset = local_export
        .checked_sub(local_base)
        .with_context(|| format!("{func} resolved outside {module}"))?;
    let remote_module = find_remote_module(process, module)
        .with_context(|| format!("Failed to locate remote {module}"))?;
    if offset >= remote_module.size() {
        bail!("{func} resolved outside {module}");
    }
    remote_module
        .base()
        .checked_add(offset)
        .with_context(|| format!("Remote {func} address overflowed"))
}

/// The DLL file name a loaded module will report, used to confirm a load that
/// has no thread exit code to read.
fn dll_file_name(dll_path: &Path) -> Result<String> {
    dll_path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .context("DLL path has no file name")
}

/// Poll the target's module list until the DLL appears, or time out.
fn wait_for_remote_module(process: &RemoteProcess, file_name: &str) -> Result<()> {
    let deadline = Instant::now() + MODULE_POLL_TIMEOUT;
    loop {
        if find_remote_module(process, file_name).is_ok() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            bail!("{file_name} did not appear in the target within the timeout");
        }
        std::thread::sleep(MODULE_POLL_STEP);
    }
}

/// Thread IDs owned by `process_id`, from a ToolHelp snapshot.
fn thread_ids(process_id: u32) -> Result<Vec<u32>> {
    let snapshot = unsafe { Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)?) };
    let mut entry = THREADENTRY32 {
        dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut ids = Vec::new();
    unsafe { Thread32First(*snapshot, &mut entry) }.context("Failed to read the thread list")?;
    loop {
        if entry.th32OwnerProcessID == process_id {
            ids.push(entry.th32ThreadID);
        }
        if unsafe { Thread32Next(*snapshot, &mut entry) }.is_err() {
            break;
        }
    }
    Ok(ids)
}

fn open_thread(
    tid: u32,
    access: windows::Win32::System::Threading::THREAD_ACCESS_RIGHTS,
) -> Result<Owned<HANDLE>> {
    let handle =
        unsafe { OpenThread(access, false, tid) }.context("Failed to open a target thread")?;
    Ok(unsafe { Owned::new(handle) })
}

/// Thread hijack: redirect one existing thread to a stub that calls LoadLibraryW
/// and then resumes the thread exactly where it was.
fn load_via_hijack(process: &RemoteProcess, process_id: u32, dll_path: &Path) -> Result<()> {
    let file_name = dll_file_name(dll_path)?;
    let path_memory = write_dll_path(process, dll_path)?;
    let load_library = remote_load_library_address(process)?;
    let path_base = path_memory.base();
    // The stub keeps using the path string, so the allocation must outlive it.
    path_memory.leak();

    let threads = thread_ids(process_id)?;
    if threads.is_empty() {
        bail!("Target has no threads to hijack");
    }
    let mut last_error = None;
    for tid in threads {
        match hijack_thread(process, tid, load_library, path_base) {
            Ok(()) => return wait_for_remote_module(process, &file_name),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| anyhow::anyhow!("No target thread could be hijacked")))
}

fn hijack_thread(
    process: &RemoteProcess,
    tid: u32,
    load_library: usize,
    path_address: usize,
) -> Result<()> {
    let access = THREAD_SUSPEND_RESUME
        | THREAD_GET_CONTEXT
        | THREAD_SET_CONTEXT
        | THREAD_QUERY_INFORMATION;
    let thread = open_thread(tid, access)?;
    if unsafe { SuspendThread(*thread) } == u32::MAX {
        bail!("Failed to suspend thread {tid}");
    }
    // Resume the thread whatever happens, so a failure never freezes the target.
    let outcome = (|| {
        let mut context = CONTEXT {
            ContextFlags: CONTEXT_FLAGS(CONTEXT_FULL_AMD64),
            ..Default::default()
        };
        unsafe { GetThreadContext(*thread, &mut context) }.context("GetThreadContext failed")?;
        let stub = build_hijack_stub(path_address as u64, load_library as u64, context.Rip);
        let allocation = process
            .allocate_rwx(stub.len())
            .map_err(|error| anyhow::anyhow!("Failed to allocate hijack stub: {error}"))?;
        process
            .write(allocation.base(), &stub)
            .map_err(|error| anyhow::anyhow!("Failed to write hijack stub: {error}"))?;
        context.Rip = allocation.base() as u64;
        unsafe { SetThreadContext(*thread, &context) }.context("SetThreadContext failed")?;
        allocation.leak();
        Ok(())
    })();
    unsafe { ResumeThread(*thread) };
    outcome
}

/// QueueUserAPC: hand every thread an APC that calls LoadLibraryW. It runs when
/// a thread next enters an alertable wait.
fn load_via_apc(process: &RemoteProcess, process_id: u32, dll_path: &Path) -> Result<()> {
    let file_name = dll_file_name(dll_path)?;
    let path_memory = write_dll_path(process, dll_path)?;
    let load_library = remote_load_library_address(process)?;
    let path_base = path_memory.base();
    path_memory.leak();

    let threads = thread_ids(process_id)?;
    let apc: PAPCFUNC =
        Some(unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize)>(load_library) });
    let mut queued = 0;
    for tid in threads {
        if let Ok(thread) = open_thread(tid, THREAD_SET_CONTEXT) {
            if unsafe { QueueUserAPC(apc, *thread, path_base) } != 0 {
                queued += 1;
            }
        }
    }
    if queued == 0 {
        bail!("Could not queue an APC to any target thread");
    }
    wait_for_remote_module(process, &file_name)
}

/// LdrLoadDll: run a stub that calls ntdll!LdrLoadDll, one layer below kernel32's
/// LoadLibrary.
fn load_via_ldr(process: &RemoteProcess, dll_path: &Path) -> Result<()> {
    let file_name = dll_file_name(dll_path)?;
    let wide: Vec<u16> = dll_path.as_os_str().encode_wide().chain([0]).collect();
    let path_bytes = wide.len() * 2;
    // Block layout in the target: UNICODE_STRING (16 bytes) then the wide path.
    let block = process
        .allocate_rw(16 + path_bytes)
        .map_err(|error| anyhow::anyhow!("Failed to allocate LdrLoadDll data: {error}"))?;
    let buffer = block.base() + 16;
    let mut unicode_string = Vec::with_capacity(16);
    unicode_string.extend_from_slice(&(((wide.len() - 1) * 2) as u16).to_le_bytes()); // Length
    unicode_string.extend_from_slice(&((wide.len() * 2) as u16).to_le_bytes()); // MaximumLength
    unicode_string.extend_from_slice(&[0u8; 4]); // padding before the 8-byte pointer
    unicode_string.extend_from_slice(&(buffer as u64).to_le_bytes()); // Buffer
    let wide_bytes: Vec<u8> = wide.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    write_all(process, block.base(), &unicode_string)?;
    write_all(process, buffer, &wide_bytes)?;

    let ldr_load_dll = remote_export_address(process, "ntdll.dll", "LdrLoadDll")?;
    let stub = build_ldr_stub(block.base() as u64, ldr_load_dll as u64);
    let stub_memory = process
        .allocate_rwx(stub.len())
        .map_err(|error| anyhow::anyhow!("Failed to allocate LdrLoadDll stub: {error}"))?;
    write_all(process, stub_memory.base(), &stub)?;

    let handle = HANDLE(process.handle() as *mut c_void);
    let thread = create_remote_thread(handle, stub_memory.base(), 0)?;
    let waited = unsafe { WaitForSingleObject(*thread, INJECTION_TIMEOUT_MS) };
    // The data and stub must survive a timeout, since the stub may still run.
    block.leak();
    stub_memory.leak();
    if waited != WAIT_OBJECT_0 {
        bail!("Timed out waiting for LdrLoadDll");
    }
    wait_for_remote_module(process, &file_name)
}

fn write_all(process: &RemoteProcess, address: usize, bytes: &[u8]) -> Result<()> {
    let written = process
        .write(address, bytes)
        .map_err(|error| anyhow::anyhow!("Failed to write to target: {error}"))?;
    if written != bytes.len() {
        bail!("Only {written}/{} bytes were written to the target", bytes.len());
    }
    Ok(())
}

// CONTEXT_AMD64 | CONTROL | INTEGER | FLOATING_POINT: enough to read and reset Rip.
const CONTEXT_FULL_AMD64: u32 = 0x0010_000B;

/// Stub run by a hijacked thread: save volatile registers and flags, call
/// `LoadLibraryW(path)`, restore them, and jump back to the original Rip. Jumping
/// through an embedded pointer means no register is clobbered at the return.
fn build_hijack_stub(path: u64, load_library: u64, original_rip: u64) -> Vec<u8> {
    let mut stub = vec![
        0x50, // push rax
        0x51, // push rcx
        0x52, // push rdx
        0x41, 0x50, // push r8
        0x41, 0x51, // push r9
        0x41, 0x52, // push r10
        0x41, 0x53, // push r11
        0x9C, // pushfq
        0x48, 0x89, 0xE0, // mov rax, rsp
        0x48, 0x83, 0xE4, 0xF0, // and rsp, -16
        0x48, 0x83, 0xEC, 0x30, // sub rsp, 0x30
        0x48, 0x89, 0x44, 0x24, 0x28, // mov [rsp+0x28], rax
        0x48, 0xB9, // mov rcx, imm64
    ];
    stub.extend_from_slice(&path.to_le_bytes());
    stub.extend_from_slice(&[0x49, 0xBA]); // mov r10, imm64
    stub.extend_from_slice(&load_library.to_le_bytes());
    stub.extend_from_slice(&[
        0x41, 0xFF, 0xD2, // call r10
        0x48, 0x8B, 0x64, 0x24, 0x28, // mov rsp, [rsp+0x28]
        0x9D, // popfq
        0x41, 0x5B, // pop r11
        0x41, 0x5A, // pop r10
        0x41, 0x59, // pop r9
        0x41, 0x58, // pop r8
        0x5A, // pop rdx
        0x59, // pop rcx
        0x58, // pop rax
        0xFF, 0x25, 0x00, 0x00, 0x00, 0x00, // jmp [rip+0]
    ]);
    stub.extend_from_slice(&original_rip.to_le_bytes());
    stub
}

/// Stub that calls `LdrLoadDll(NULL, NULL, &unicode_string, &handle)` and returns
/// the loaded handle, which the thread exit code and the module list both confirm.
fn build_ldr_stub(unicode_string: u64, ldr_load_dll: u64) -> Vec<u8> {
    let mut stub = vec![
        0x48, 0x83, 0xEC, 0x38, // sub rsp, 0x38
        0x48, 0x31, 0xC9, // xor rcx, rcx
        0x48, 0x31, 0xD2, // xor rdx, rdx
        0x49, 0xB8, // mov r8, imm64 (&UNICODE_STRING)
    ];
    stub.extend_from_slice(&unicode_string.to_le_bytes());
    stub.extend_from_slice(&[0x4C, 0x8D, 0x4C, 0x24, 0x20]); // lea r9, [rsp+0x20]
    stub.extend_from_slice(&[0x48, 0xB8]); // mov rax, imm64 (LdrLoadDll)
    stub.extend_from_slice(&ldr_load_dll.to_le_bytes());
    stub.extend_from_slice(&[
        0xFF, 0xD0, // call rax
        0x48, 0x8B, 0x44, 0x24, 0x20, // mov rax, [rsp+0x20] (return the handle)
        0x48, 0x83, 0xC4, 0x38, // add rsp, 0x38
        0xC3, // ret
    ]);
    stub
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hijack_stub_is_balanced_and_returns_through_the_embedded_rip() {
        let stub = build_hijack_stub(0x1111_2222_3333_4444, 0xAAAA_BBBB_CCCC_DDDD, 0x7FF6_0000_1000);
        // Ends with jmp [rip+0] followed by the 8-byte original Rip.
        assert_eq!(&stub[stub.len() - 14..stub.len() - 8], &[0xFF, 0x25, 0, 0, 0, 0]);
        assert_eq!(&stub[stub.len() - 8..], &0x7FF6_0000_1000u64.to_le_bytes());
    }

    #[test]
    fn ldr_stub_calls_through_rax_and_returns_the_handle() {
        let stub = build_ldr_stub(0x1000, 0x2000);
        assert_eq!(&stub[..4], &[0x48, 0x83, 0xEC, 0x38]); // sub rsp, 0x38
        assert_eq!(stub.last(), Some(&0xC3)); // ret
        // mov rax, [rsp+0x20] before the ret keeps the handle as the exit code.
        assert!(stub.windows(5).any(|w| w == [0x48, 0x8B, 0x44, 0x24, 0x20]));
    }
}
