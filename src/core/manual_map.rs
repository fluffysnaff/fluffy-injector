//! Remote manual mapping: load a DLL into a target process without the Windows
//! loader, so the module is never registered in the PEB module lists and the
//! source file is never opened by the OS loader (so it is never locked).
//!
//! The image is built and relocated in this process, imports are resolved
//! eagerly, then the finished image plus a tiny call stub are written into the
//! target and run with `NtCreateThreadEx`.
//!
//! Import addresses are resolved here with `GetProcAddress` and used directly in
//! the target. This is correct for forwarded exports and for every shared system
//! DLL, because a given module shares one base address across all processes in a
//! boot session. It is wrong only for a non-system dependency that the target
//! relocates to a different base than this injector; use the Standard method for
//! such a DLL.

use anyhow::{bail, Context, Result};
use std::collections::HashSet;
use std::ffi::c_void;
use std::path::Path;
use windows::core::{s, PCSTR};
use windows::Win32::Foundation::{HANDLE, HMODULE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryA};
use windows::Win32::System::Threading::{GetExitCodeThread, WaitForSingleObject};
use wraith::manipulation::remote::RemoteProcess;
use wraith::structures::pe::{DataDirectoryType, RelocationType};

use super::injector::{create_remote_thread, open_target, INJECTION_TIMEOUT_MS};

const IMAGE_ORDINAL_FLAG64: u64 = 0x8000_0000_0000_0000;
const DLL_PROCESS_ATTACH: u32 = 1;
const PAGE_EXECUTE_READWRITE: u32 = 0x40;

/// Manually map `dll_path` into the process identified by `process_id`. With
/// `erase_header`, the PE headers are zeroed after load, so a scanner cannot read
/// them from the mapped region.
pub(crate) fn inject(process_id: u32, dll_path: &Path, erase_header: bool) -> Result<()> {
    let bytes = std::fs::read(dll_path).context("Failed to read the DLL")?;
    let process = open_target(process_id)?;
    map_into(&process, &bytes, erase_header)
}

fn map_into(process: &RemoteProcess, bytes: &[u8], erase_header: bool) -> Result<()> {
    let pe = Pe::parse(bytes)?;
    if !pe.is_64bit {
        bail!("Manual mapping supports 64-bit DLLs only");
    }

    // Lay the file out in memory as the loader would: headers, then each section
    // at its virtual address, in a zero-filled buffer of the full image size.
    let mut image = vec![0u8; pe.size_of_image];
    let header_size = pe.size_of_headers.min(bytes.len());
    image[..header_size].copy_from_slice(&bytes[..header_size]);
    for section in &pe.sections {
        let copy = section.raw_size.min(section.virtual_size);
        if copy == 0 {
            continue;
        }
        let src = section.raw_ptr..section.raw_ptr + copy;
        let dst = section.virtual_address..section.virtual_address + copy;
        let src = bytes.get(src).context("Section raw data out of bounds")?;
        image
            .get_mut(dst)
            .context("Section virtual range out of bounds")?
            .copy_from_slice(src);
    }

    // Reserve the image in the target, preferring its own base so most DLLs need
    // no relocation at all.
    let allocation = process
        .allocate_at(pe.preferred_base, pe.size_of_image, PAGE_EXECUTE_READWRITE)
        .or_else(|_| process.allocate(pe.size_of_image, PAGE_EXECUTE_READWRITE))
        .map_err(|error| anyhow::anyhow!("Failed to allocate image in target: {error}"))?;
    let base = allocation.base();

    apply_relocations(&mut image, &pe, base)?;
    // After relocation the TLS callback pointers are final target addresses.
    let tls_callbacks = read_tls_callbacks(&image, &pe, base)?;
    resolve_imports(process, &mut image, &pe)?;

    let written = process
        .write(base, &image)
        .map_err(|error| anyhow::anyhow!("Failed to write image to target: {error}"))?;
    if written != image.len() {
        bail!("Only {written}/{} image bytes were written", image.len());
    }

    run_entry(process, base, pe.entry_point_rva, &tls_callbacks)?;
    if erase_header {
        // Best-effort cloaking: wipe the PE headers now that nothing else needs them.
        let _ = process.write(base, &vec![0u8; pe.size_of_headers.min(pe.size_of_image)]);
    }
    // The thread owns the image and stub for the lifetime of the module.
    allocation.leak();
    Ok(())
}

fn apply_relocations(image: &mut [u8], pe: &Pe, base: usize) -> Result<()> {
    let delta = (base as i64).wrapping_sub(pe.preferred_base as i64);
    if delta == 0 {
        return Ok(());
    }
    let Some((start, size)) = pe.directory(DataDirectoryType::Basereloc) else {
        bail!("DLL has no relocations and could not be mapped at its preferred base");
    };
    let mut offset = start;
    let end = start + size;
    while offset + 8 <= end {
        let page_rva = read_u32(image, offset)? as usize;
        let block_size = read_u32(image, offset + 4)? as usize;
        if block_size < 8 {
            break;
        }
        let entries = (block_size - 8) / 2;
        for index in 0..entries {
            let entry = read_u16(image, offset + 8 + index * 2)?;
            let reloc_type = RelocationType::from((entry >> 12) as u8);
            let target = page_rva + (entry & 0x0FFF) as usize;
            match reloc_type {
                RelocationType::Dir64 => {
                    let value = read_u64(image, target)?;
                    write_u64(image, target, value.wrapping_add(delta as u64))?;
                }
                RelocationType::Absolute => {}
                other => bail!("Unsupported relocation type {other:?}"),
            }
        }
        offset += block_size;
    }
    Ok(())
}

fn read_tls_callbacks(image: &[u8], pe: &Pe, base: usize) -> Result<Vec<u64>> {
    let Some((start, _)) = pe.directory(DataDirectoryType::Tls) else {
        return Ok(Vec::new());
    };
    // IMAGE_TLS_DIRECTORY64.AddressOfCallBacks is at offset 24; it is a VA that
    // relocation has already rebased onto the target image.
    let callbacks_va = read_u64(image, start + 24)?;
    if callbacks_va == 0 {
        return Ok(Vec::new());
    }
    let mut rva = (callbacks_va as usize)
        .checked_sub(base)
        .context("TLS callback array outside the mapped image")?;
    let mut callbacks = Vec::new();
    loop {
        let entry = read_u64(image, rva)?;
        if entry == 0 {
            break;
        }
        callbacks.push(entry);
        rva += 8;
    }
    Ok(callbacks)
}

fn resolve_imports(process: &RemoteProcess, image: &mut [u8], pe: &Pe) -> Result<()> {
    let Some((start, _)) = pe.directory(DataDirectoryType::Import) else {
        return Ok(());
    };
    let load_library = remote_load_library_a()?;
    let mut loaded_remote = HashSet::new();
    let mut descriptor = start;
    loop {
        // IMAGE_IMPORT_DESCRIPTOR: OriginalFirstThunk(0), Name(12), FirstThunk(16).
        let original_first_thunk = read_u32(image, descriptor)? as usize;
        let name_rva = read_u32(image, descriptor + 12)? as usize;
        let first_thunk = read_u32(image, descriptor + 16)? as usize;
        if name_rva == 0 && first_thunk == 0 {
            break;
        }
        let name = read_cstr(image, name_rva)?;
        let dll = String::from_utf8_lossy(&name).into_owned();
        let module = load_dependency(process, load_library, &name, &mut loaded_remote)?;

        let lookup = if original_first_thunk != 0 {
            original_first_thunk
        } else {
            first_thunk
        };
        let mut index = 0;
        loop {
            let entry = read_u64(image, lookup + index * 8)?;
            if entry == 0 {
                break;
            }
            let address = if entry & IMAGE_ORDINAL_FLAG64 != 0 {
                let ordinal = (entry & 0xFFFF) as usize;
                resolve_proc(module, PCSTR(ordinal as *const u8))
                    .with_context(|| format!("{dll} has no export #{ordinal}"))?
            } else {
                // IMAGE_IMPORT_BY_NAME: 2-byte hint, then a C string.
                let mut func = read_cstr(image, (entry as usize & 0x7FFF_FFFF) + 2)?;
                let shown = String::from_utf8_lossy(&func).into_owned();
                func.push(0);
                resolve_proc(module, PCSTR(func.as_ptr()))
                    .with_context(|| format!("{dll} has no export {shown}"))?
            };
            write_u64(image, first_thunk + index * 8, address as u64)?;
            index += 1;
        }
        descriptor += 20;
    }
    Ok(())
}

/// Ensure a dependency is present in the target and return its handle in this
/// process for export resolution.
fn load_dependency(
    process: &RemoteProcess,
    load_library: usize,
    name: &[u8],
    loaded_remote: &mut HashSet<Vec<u8>>,
) -> Result<HMODULE> {
    if loaded_remote.insert(name.to_vec()) {
        let mut ansi = name.to_vec();
        ansi.push(0);
        let allocation = process
            .allocate_rw(ansi.len())
            .map_err(|error| anyhow::anyhow!("Failed to allocate dependency name: {error}"))?;
        process
            .write(allocation.base(), &ansi)
            .map_err(|error| anyhow::anyhow!("Failed to write dependency name: {error}"))?;
        let process_handle = HANDLE(process.handle() as *mut c_void);
        let thread = create_remote_thread(process_handle, load_library, allocation.base())
            .with_context(|| {
                format!("Failed to load {} in target", String::from_utf8_lossy(name))
            })?;
        unsafe { WaitForSingleObject(*thread, INJECTION_TIMEOUT_MS) };
    }
    let mut ansi = name.to_vec();
    ansi.push(0);
    let module = unsafe { LoadLibraryA(PCSTR(ansi.as_ptr())) }.with_context(|| {
        format!(
            "Failed to load dependency {}",
            String::from_utf8_lossy(name)
        )
    })?;
    Ok(module)
}

fn resolve_proc(module: HMODULE, name: PCSTR) -> Option<usize> {
    unsafe { GetProcAddress(module, name) }.map(|proc| proc as usize)
}

fn remote_load_library_a() -> Result<usize> {
    let kernel32 = unsafe { GetModuleHandleA(s!("kernel32.dll")) }
        .context("Failed to locate kernel32.dll")?;
    let proc = unsafe { GetProcAddress(kernel32, s!("LoadLibraryA")) }
        .context("Failed to locate LoadLibraryA")?;
    Ok(proc as usize)
}

/// Write the DllMain/TLS call stub and run it on a remote thread.
fn run_entry(
    process: &RemoteProcess,
    base: usize,
    entry_point_rva: u32,
    tls_callbacks: &[u64],
) -> Result<()> {
    let entry = (entry_point_rva != 0).then(|| (base + entry_point_rva as usize) as u64);
    let stub = build_stub(base as u64, tls_callbacks, entry);
    let allocation = process
        .allocate(stub.len(), PAGE_EXECUTE_READWRITE)
        .map_err(|error| anyhow::anyhow!("Failed to allocate stub in target: {error}"))?;
    process
        .write(allocation.base(), &stub)
        .map_err(|error| anyhow::anyhow!("Failed to write stub to target: {error}"))?;
    let process_handle = HANDLE(process.handle() as *mut c_void);
    let handle =
        create_remote_thread(process_handle, allocation.base(), 0).context("Failed to run entry point")?;
    match unsafe { WaitForSingleObject(*handle, INJECTION_TIMEOUT_MS) } {
        WAIT_OBJECT_0 => {}
        WAIT_TIMEOUT => {
            allocation.leak();
            bail!("Timed out waiting for the mapped entry point");
        }
        status => {
            allocation.leak();
            bail!("Waiting for the mapped entry point failed with status {}", status.0);
        }
    }
    let mut result = 0;
    unsafe { GetExitCodeThread(*handle, &mut result) }.context("Failed to read entry point result")?;
    // The stub keeps the DllMain BOOL in the exit code; a well-behaved DLL
    // returns TRUE, and TLS-only DLLs report TRUE explicitly.
    allocation.leak();
    if result == 0 {
        bail!("The mapped DLL's entry point returned FALSE");
    }
    Ok(())
}

/// x86-64 stub: run each TLS callback then DllMain, all with
/// `(image_base, DLL_PROCESS_ATTACH, 0)`, leaving DllMain's BOOL in the exit code.
fn build_stub(base: u64, tls_callbacks: &[u64], entry: Option<u64>) -> Vec<u8> {
    let mut stub = Vec::new();
    stub.extend_from_slice(&[0x48, 0x83, 0xEC, 0x28]); // sub rsp, 0x28
    for &callback in tls_callbacks {
        push_call(&mut stub, base, callback);
    }
    if let Some(entry) = entry {
        push_call(&mut stub, base, entry);
    }
    if entry.is_none() {
        stub.extend_from_slice(&[0xB8, 0x01, 0x00, 0x00, 0x00]); // mov eax, 1
    }
    stub.extend_from_slice(&[0x48, 0x83, 0xC4, 0x28]); // add rsp, 0x28
    stub.push(0xC3); // ret
    stub
}

fn push_call(stub: &mut Vec<u8>, base: u64, target: u64) {
    stub.extend_from_slice(&[0x48, 0xB9]); // mov rcx, imm64
    stub.extend_from_slice(&base.to_le_bytes());
    stub.extend_from_slice(&[0xBA, DLL_PROCESS_ATTACH as u8, 0x00, 0x00, 0x00]); // mov edx, 1
    stub.extend_from_slice(&[0x4D, 0x31, 0xC0]); // xor r8, r8
    stub.extend_from_slice(&[0x48, 0xB8]); // mov rax, imm64
    stub.extend_from_slice(&target.to_le_bytes());
    stub.extend_from_slice(&[0xFF, 0xD0]); // call rax
}

/// The minimal PE facts needed to lay out and fix up the image.
struct Pe {
    is_64bit: bool,
    size_of_image: usize,
    size_of_headers: usize,
    preferred_base: usize,
    entry_point_rva: u32,
    sections: Vec<Section>,
    directories: Vec<(u32, u32)>,
}

struct Section {
    virtual_address: usize,
    virtual_size: usize,
    raw_ptr: usize,
    raw_size: usize,
}

impl Pe {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let parsed = wraith::manipulation::manual_map::ParsedPe::parse(bytes)
            .map_err(|error| anyhow::anyhow!("Invalid PE file: {error}"))?;
        let directories = (0..16)
            .map(|index| {
                parsed
                    .optional_header_64()
                    .and_then(|header| header.data_directory.get(index))
                    .map(|dir| (dir.virtual_address, dir.size))
                    .unwrap_or((0, 0))
            })
            .collect();
        let sections = parsed
            .sections()
            .iter()
            .map(|section| Section {
                virtual_address: section.virtual_address as usize,
                virtual_size: section.virtual_size as usize,
                raw_ptr: section.pointer_to_raw_data as usize,
                raw_size: section.size_of_raw_data as usize,
            })
            .collect();
        Ok(Self {
            is_64bit: parsed.is_64bit(),
            size_of_image: parsed.size_of_image(),
            size_of_headers: parsed.size_of_headers(),
            preferred_base: parsed.preferred_base(),
            entry_point_rva: parsed.entry_point_rva(),
            sections,
            directories,
        })
    }

    fn directory(&self, kind: DataDirectoryType) -> Option<(usize, usize)> {
        let (rva, size) = self.directories.get(kind.index()).copied()?;
        (rva != 0 && size != 0).then_some((rva as usize, size as usize))
    }
}

fn read_u16(buf: &[u8], offset: usize) -> Result<u16> {
    let slice = buf
        .get(offset..offset + 2)
        .context("Read past end of image")?;
    Ok(u16::from_le_bytes(slice.try_into().unwrap()))
}

fn read_u32(buf: &[u8], offset: usize) -> Result<u32> {
    let slice = buf
        .get(offset..offset + 4)
        .context("Read past end of image")?;
    Ok(u32::from_le_bytes(slice.try_into().unwrap()))
}

fn read_u64(buf: &[u8], offset: usize) -> Result<u64> {
    let slice = buf
        .get(offset..offset + 8)
        .context("Read past end of image")?;
    Ok(u64::from_le_bytes(slice.try_into().unwrap()))
}

fn write_u64(buf: &mut [u8], offset: usize, value: u64) -> Result<()> {
    let slice = buf
        .get_mut(offset..offset + 8)
        .context("Write past end of image")?;
    slice.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn read_cstr(buf: &[u8], offset: usize) -> Result<Vec<u8>> {
    let slice = buf.get(offset..).context("String past end of image")?;
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    Ok(slice[..end].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_calls_tls_then_entry_and_preserves_the_dllmain_result() {
        let stub = build_stub(0x1000, &[0x2000], Some(0x3000));
        // sub rsp,0x28 + two call blocks (30 bytes each) + add rsp,0x28 + ret.
        assert_eq!(stub.len(), 4 + 30 * 2 + 4 + 1);
        assert_eq!(&stub[..4], &[0x48, 0x83, 0xEC, 0x28]);
        assert_eq!(stub.last(), Some(&0xC3));
        // No `mov eax` clobber when there is an entry point.
        assert!(!stub.windows(5).any(|w| w == [0xB8, 0x01, 0x00, 0x00, 0x00]));
    }

    #[test]
    fn stub_reports_true_when_there_is_no_entry_point() {
        let stub = build_stub(0x1000, &[], None);
        assert_eq!(stub.len(), 4 + 5 + 4 + 1);
        assert!(stub.windows(5).any(|w| w == [0xB8, 0x01, 0x00, 0x00, 0x00]));
    }

    #[test]
    fn parsing_self_exposes_sections_and_directories() {
        let bytes = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let pe = Pe::parse(&bytes).unwrap();
        assert!(pe.is_64bit);
        assert!(pe.size_of_image > 0);
        assert!(!pe.sections.is_empty());
    }
}
