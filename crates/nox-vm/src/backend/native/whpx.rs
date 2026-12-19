//! Dynamic FFI bindings and native microVM engine for Windows Hypervisor Platform (`WinHvPlatform.dll`).
//! Uses `LoadLibraryA` + `GetProcAddress` so `nox-vm.exe` runs cleanly on ALL Windows 10/11 PCs
//! even when Hyper-V / Windows Hypervisor Platform is not enabled.

#[cfg(target_os = "windows")]
use std::ffi::c_void;

#[cfg(target_os = "windows")]
use super::boot::LoadedLinuxKernel;
#[cfg(target_os = "windows")]
use super::memory::GuestMemory;
#[cfg(target_os = "windows")]
use super::serial::Serial16550;

#[cfg(target_os = "windows")]
type HResult = i32;
#[cfg(target_os = "windows")]
type WhvPartitionHandle = *mut c_void;

#[cfg(target_os = "windows")]
const WHV_CAPABILITY_HYPERVISOR_PRESENT: u32 = 0x0000_0000;
#[cfg(target_os = "windows")]
const WHV_PARTITION_PROPERTY_PROCESSOR_COUNT: u32 = 0x0000_1000;
#[cfg(target_os = "windows")]
const WHV_MAP_GPA_RANGE_FLAG_RWX: u32 = 0x0000_0007;

// WHV_REGISTER_NAME values (from WinHvPlatformDefs.h)
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_RSI: u32 = 0x0000_0006;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_RIP: u32 = 0x0000_0010;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_RFLAGS: u32 = 0x0000_0011;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_ES: u32 = 0x0000_0012;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_CS: u32 = 0x0000_0013;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_SS: u32 = 0x0000_0014;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_DS: u32 = 0x0000_0015;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_GDTR: u32 = 0x0000_001A;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_CR0: u32 = 0x0000_001C;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_CR3: u32 = 0x0000_001E;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_CR4: u32 = 0x0000_001F;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_EFER: u32 = 0x0000_2001;
#[cfg(target_os = "windows")]
const WHV_X64_REGISTER_RAX: u32 = 0x0000_0000;

#[cfg(target_os = "windows")]
const WHV_EXIT_IO_PORT_ACCESS: u32 = 0x0000_0002;
#[cfg(target_os = "windows")]
const WHV_EXIT_X64_HALT: u32 = 0x0000_0008;

#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Clone, Copy)]
struct WhvRegisterValue {
    raw: [u64; 2],
}

#[cfg(target_os = "windows")]
impl WhvRegisterValue {
    fn from_u64(v: u64) -> Self {
        Self { raw: [v, 0] }
    }

    fn segment(base: u64, limit: u32, selector: u16, attrs: u16) -> Self {
        let hi = (limit as u64) | ((selector as u64) << 32) | ((attrs as u64) << 48);
        Self { raw: [base, hi] }
    }

    fn table(base: u64, limit: u16) -> Self {
        // WHV_X64_TABLE_REGISTER: [u16 pad[3], u16 limit, u64 base]
        let lo = (limit as u64) << 48;
        Self { raw: [lo, base] }
    }
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct WhvRunVpExitContext {
    exit_reason: u32,
    reserved: u32,
    vp_context: [u8; 40], // WHV_VP_EXIT_CONTEXT (40 bytes)
    payload: [u8; 160],
}

#[cfg(target_os = "windows")]
struct WhpxApi {
    get_capability: unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> HResult,
    create_partition: unsafe extern "system" fn(*mut WhvPartitionHandle) -> HResult,
    delete_partition: unsafe extern "system" fn(WhvPartitionHandle) -> HResult,
    set_partition_property:
        unsafe extern "system" fn(WhvPartitionHandle, u32, *const c_void, u32) -> HResult,
    setup_partition: unsafe extern "system" fn(WhvPartitionHandle) -> HResult,
    map_gpa_range:
        unsafe extern "system" fn(WhvPartitionHandle, *const c_void, u64, u64, u32) -> HResult,
    create_vp: unsafe extern "system" fn(WhvPartitionHandle, u32, u32) -> HResult,
    set_vp_regs: unsafe extern "system" fn(
        WhvPartitionHandle,
        u32,
        *const u32,
        u32,
        *const WhvRegisterValue,
    ) -> HResult,
    run_vp: unsafe extern "system" fn(
        WhvPartitionHandle,
        u32,
        *mut WhvRunVpExitContext,
        u32,
    ) -> HResult,
}

#[cfg(target_os = "windows")]
impl WhpxApi {
    fn load() -> Result<Self, String> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
        unsafe {
            let dll = LoadLibraryA(b"WinHvPlatform.dll\0".as_ptr());
            if dll.is_null() {
                return Err(
                    "WinHvPlatform.dll not found (Windows Hypervisor Platform optional feature not installed)"
                        .into(),
                );
            }
            macro_rules! sym {
                ($name:literal) => {{
                    let p = GetProcAddress(dll, concat!($name, "\0").as_ptr());
                    match p {
                        Some(f) => std::mem::transmute(f),
                        None => return Err(format!("missing WHPX symbol {}", $name)),
                    }
                }};
            }
            Ok(Self {
                get_capability: sym!("WHvGetCapability"),
                create_partition: sym!("WHvCreatePartition"),
                delete_partition: sym!("WHvDeletePartition"),
                set_partition_property: sym!("WHvSetPartitionProperty"),
                setup_partition: sym!("WHvSetupPartition"),
                map_gpa_range: sym!("WHvMapGpaRange"),
                create_vp: sym!("WHvCreateVirtualProcessor"),
                set_vp_regs: sym!("WHvSetVirtualProcessorRegisters"),
                run_vp: sym!("WHvRunVirtualProcessor"),
            })
        }
    }
}

#[cfg(target_os = "windows")]
pub fn probe_whpx() -> Result<bool, String> {
    let api = WhpxApi::load()?;
    let mut present: u64 = 0;
    let mut written: u32 = 0;
    let hr = unsafe {
        (api.get_capability)(
            WHV_CAPABILITY_HYPERVISOR_PRESENT,
            &mut present as *mut _ as *mut c_void,
            std::mem::size_of::<u64>() as u32,
            &mut written,
        )
    };
    if hr < 0 {
        return Err(format!("WHvGetCapability returned HRESULT {hr:#x}"));
    }
    Ok((present & 1) != 0)
}

#[cfg(target_os = "windows")]
pub fn run_whpx(mem: &GuestMemory, boot: &LoadedLinuxKernel) -> Result<(), String> {
    let api = WhpxApi::load()?;
    if !probe_whpx()? {
        return Err(
            "Windows Hypervisor Platform is not active. Enable it in 'Turn Windows features on or off'."
                .into(),
        );
    }

    let mut partition: WhvPartitionHandle = std::ptr::null_mut();
    unsafe {
        let hr = (api.create_partition)(&mut partition);
        if hr < 0 {
            return Err(format!("WHvCreatePartition failed ({hr:#x})"));
        }

        let cpu_count: u32 = 1;
        let hr = (api.set_partition_property)(
            partition,
            WHV_PARTITION_PROPERTY_PROCESSOR_COUNT,
            &cpu_count as *const _ as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        if hr < 0 {
            (api.delete_partition)(partition);
            return Err(format!("WHvSetPartitionProperty failed ({hr:#x})"));
        }

        let hr = (api.setup_partition)(partition);
        if hr < 0 {
            (api.delete_partition)(partition);
            return Err(format!("WHvSetupPartition failed ({hr:#x})"));
        }

        let hr = (api.map_gpa_range)(
            partition,
            mem.host_ptr() as *const c_void,
            0,
            mem.size() as u64,
            WHV_MAP_GPA_RANGE_FLAG_RWX,
        );
        if hr < 0 {
            (api.delete_partition)(partition);
            return Err(format!("WHvMapGpaRange failed ({hr:#x})"));
        }

        let hr = (api.create_vp)(partition, 0, 0);
        if hr < 0 {
            (api.delete_partition)(partition);
            return Err(format!("WHvCreateVirtualProcessor failed ({hr:#x})"));
        }

        // Set 64-bit long mode boot state
        let reg_names = [
            WHV_X64_REGISTER_CR3,
            WHV_X64_REGISTER_CR4,
            WHV_X64_REGISTER_CR0,
            WHV_X64_REGISTER_EFER,
            WHV_X64_REGISTER_GDTR,
            WHV_X64_REGISTER_CS,
            WHV_X64_REGISTER_DS,
            WHV_X64_REGISTER_ES,
            WHV_X64_REGISTER_SS,
            WHV_X64_REGISTER_RIP,
            WHV_X64_REGISTER_RSI,
            WHV_X64_REGISTER_RFLAGS,
        ];
        let reg_vals = [
            WhvRegisterValue::from_u64(boot.pml4_cr3),
            WhvRegisterValue::from_u64(1 << 5), // PAE
            WhvRegisterValue::from_u64((1 << 0) | (1 << 1) | (1 << 4) | (1 << 5) | (1 << 16) | (1 << 31)),
            WhvRegisterValue::from_u64((1 << 8) | (1 << 10)), // LME | LMA
            WhvRegisterValue::table(boot.gdt_base, boot.gdt_limit),
            WhvRegisterValue::segment(0, 0xFFFF_FFFF, 0x08, 0xA09B),
            WhvRegisterValue::segment(0, 0xFFFF_FFFF, 0x10, 0xC093),
            WhvRegisterValue::segment(0, 0xFFFF_FFFF, 0x10, 0xC093),
            WhvRegisterValue::segment(0, 0xFFFF_FFFF, 0x10, 0xC093),
            WhvRegisterValue::from_u64(boot.entry_rip),
            WhvRegisterValue::from_u64(boot.zero_page_rsi),
            WhvRegisterValue::from_u64(0x2),
        ];

        let hr = (api.set_vp_regs)(
            partition,
            0,
            reg_names.as_ptr(),
            reg_names.len() as u32,
            reg_vals.as_ptr(),
        );
        if hr < 0 {
            (api.delete_partition)(partition);
            return Err(format!("WHvSetVirtualProcessorRegisters failed ({hr:#x})"));
        }

        println!(
            "[nox-vm/whpx] Starting native Windows WHPX microVM (RIP={:#x}, RAM={} MiB)",
            boot.entry_rip,
            mem.size() / (1024 * 1024)
        );

        let mut serial = Serial16550::default();
        let mut exit_ctx: WhvRunVpExitContext = std::mem::zeroed();
        loop {
            let hr = (api.run_vp)(
                partition,
                0,
                &mut exit_ctx,
                std::mem::size_of::<WhvRunVpExitContext>() as u32,
            );
            if hr < 0 {
                eprintln!("[nox-vm/whpx] WHvRunVirtualProcessor error {hr:#x}");
                break;
            }
            match exit_ctx.exit_reason {
                WHV_EXIT_IO_PORT_ACCESS => {
                    // WHV_X64_IO_PORT_ACCESS_CONTEXT layout:
                    // offset 0: AccessInfo (u32: bit0=IsWrite, bits1..=3=AccessSize)
                    // offset 4: PortNumber (u16)
                    // offset 8: Rax (u64)
                    let access_info = u32::from_le_bytes(exit_ctx.payload[0..4].try_into().unwrap());
                    let port = u16::from_le_bytes(exit_ctx.payload[4..6].try_into().unwrap());
                    let rax = u64::from_le_bytes(exit_ctx.payload[8..16].try_into().unwrap());
                    let is_write = (access_info & 1) != 0;

                    // Advance RIP by instruction length (low nibble of vp_context[24])
                    let cur_rip = u64::from_le_bytes(exit_ctx.vp_context[16..24].try_into().unwrap());
                    let inst_len = (exit_ctx.vp_context[24] & 0x0F) as u64;
                    let next_rip = cur_rip.wrapping_add(inst_len.max(1));

                    if is_write {
                        if Serial16550::is_com1(port) {
                            serial.write_port(port, (rax & 0xFF) as u8);
                        }
                        let names = [WHV_X64_REGISTER_RIP];
                        let vals = [WhvRegisterValue::from_u64(next_rip)];
                        (api.set_vp_regs)(partition, 0, names.as_ptr(), 1, vals.as_ptr());
                    } else {
                        let byte = if Serial16550::is_com1(port) {
                            serial.read_port(port)
                        } else {
                            0xFF
                        };
                        let new_rax = (rax & !0xFF) | (byte as u64);
                        let names = [WHV_X64_REGISTER_RAX, WHV_X64_REGISTER_RIP];
                        let vals = [
                            WhvRegisterValue::from_u64(new_rax),
                            WhvRegisterValue::from_u64(next_rip),
                        ];
                        (api.set_vp_regs)(partition, 0, names.as_ptr(), 2, vals.as_ptr());
                    }
                }
                WHV_EXIT_X64_HALT => {
                    println!("\n[nox-vm/whpx] Guest halted cleanly.");
                    break;
                }
                other => {
                    println!("\n[nox-vm/whpx] VM exit reason {other:#x}.");
                    break;
                }
            }
        }

        (api.delete_partition)(partition);
    }

    Ok(())
}
