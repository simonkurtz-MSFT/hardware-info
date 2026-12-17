//! Static facts about the machine: CPU name, processor count, architecture.

use crate::model::Arch;

/// Maps a `PROCESSOR_ARCHITECTURE_*` code to [`Arch`].
pub fn arch_from_code(code: u16) -> Arch {
    match code {
        9 => Arch::X64,
        12 => Arch::Arm64,
        _ => Arch::Other,
    }
}

#[cfg(windows)]
pub use platform::detect;

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows_sys::Win32::System::SystemInformation::{GetNativeSystemInfo, SYSTEM_INFO};
    use windows_sys::Win32::System::Threading::GetActiveProcessorCount;

    use super::arch_from_code;
    use crate::model::{Arch, SystemInfo};
    use crate::win::{string_from_wide_buf, wide};

    const ALL_PROCESSOR_GROUPS: u16 = 0xFFFF;

    pub fn detect() -> SystemInfo {
        SystemInfo {
            cpu_name: cpu_name().unwrap_or_else(|| "Unknown processor".to_string()),
            logical_processors: logical_processors(),
            build_arch: Arch::current_build(),
            native_arch: native_arch(),
        }
    }

    fn cpu_name() -> Option<String> {
        let subkey = wide("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
        let value = wide("ProcessorNameString");
        let mut buf = [0u16; 256];
        let mut size = std::mem::size_of_val(&buf) as u32;
        // SAFETY: the strings are NUL-terminated, and `buf`/`size` describe the
        // same writable buffer.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let name = string_from_wide_buf(&buf);
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        (!name.is_empty()).then_some(name)
    }

    fn logical_processors() -> u32 {
        // SAFETY: takes a group number and has no pointer arguments.
        unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }
    }

    fn native_arch() -> Arch {
        // SAFETY: SYSTEM_INFO is plain data; zero is a valid initial value.
        let mut info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is a valid out-pointer.
        unsafe { GetNativeSystemInfo(&mut info) };
        // SAFETY: wProcessorArchitecture is the active field of the union
        // after a successful call.
        let code = unsafe { info.Anonymous.Anonymous.wProcessorArchitecture };
        arch_from_code(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_architecture_codes() {
        assert_eq!(arch_from_code(9), Arch::X64);
        assert_eq!(arch_from_code(12), Arch::Arm64);
        assert_eq!(arch_from_code(0), Arch::Other);
    }
}
