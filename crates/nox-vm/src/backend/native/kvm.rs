#[cfg(target_os = "linux")]
use std::fs::OpenOptions;
#[cfg(target_os = "linux")]
use std::os::unix::io::AsRawFd;

#[cfg(target_os = "linux")]
use super::boot::LoadedLinuxKernel;
#[cfg(target_os = "linux")]
use super::memory::GuestMemory;
#[cfg(target_os = "linux")]
use super::serial::Serial16550;

#[cfg(target_os = "linux")]
const KVM_GET_API_VERSION: libc::c_ulong = 0xAE00;
#[cfg(target_os = "linux")]
const KVM_CREATE_VM: libc::c_ulong = 0xAE01;
#[cfg(target_os = "linux")]
const KVM_GET_VCPU_MMAP_SIZE: libc::c_ulong = 0xAE04;
#[cfg(target_os = "linux")]
const KVM_CREATE_VCPU: libc::c_ulong = 0xAE41;
#[cfg(target_os = "linux")]
const KVM_SET_USER_MEMORY_REGION: libc::c_ulong = 0x4020_AE46;
#[cfg(target_os = "linux")]
const KVM_RUN: libc::c_ulong = 0xAE80;
#[cfg(target_os = "linux")]
const KVM_GET_REGS: libc::c_ulong = 0x8090_AE81;
#[cfg(target_os = "linux")]
const KVM_SET_REGS: libc::c_ulong = 0x4090_AE82;
#[cfg(target_os = "linux")]
const KVM_GET_SREGS: libc::c_ulong = 0x8138_AE83;
#[cfg(target_os = "linux")]
const KVM_SET_SREGS: libc::c_ulong = 0x4138_AE84;

#[cfg(target_os = "linux")]
const KVM_EXIT_IO: u32 = 2;
#[cfg(target_os = "linux")]
const KVM_EXIT_HLT: u32 = 5;
#[cfg(target_os = "linux")]
const KVM_EXIT_SHUTDOWN: u32 = 8;
#[cfg(target_os = "linux")]
const KVM_EXIT_IO_IN: u8 = 0;
#[cfg(target_os = "linux")]
const KVM_EXIT_IO_OUT: u8 = 1;

#[cfg(target_os = "linux")]
#[repr(C)]
struct KvmUserspaceMemoryRegion {
    slot: u32,
    flags: u32,
    guest_phys_addr: u64,
    memory_size: u64,
    userspace_addr: u64,
}

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Default)]
struct KvmRegs {
    rax: u64, rbx: u64, rcx: u64, rdx: u64,
    rsi: u64, rdi: u64, rsp: u64, rbp: u64,
    r8: u64, r9: u64, r10: u64, r11: u64,
    r12: u64, r13: u64, r14: u64, r15: u64,
    rip: u64, rflags: u64,
}

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct KvmSegment {
    base: u64,
    limit: u32,
    selector: u16,
    type_: u8,
    present: u8,
    dpl: u8,
    db: u8,
    s: u8,
    l: u8,
    g: u8,
    avl: u8,
    unusable: u8,
    padding: u8,
}

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct KvmDtable {
    base: u64,
    limit: u16,
    padding: [u16; 3],
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct KvmSregs {
    cs: KvmSegment,
    ds: KvmSegment,
    es: KvmSegment,
    fs: KvmSegment,
    gs: KvmSegment,
    ss: KvmSegment,
    tr: KvmSegment,
    ldt: KvmSegment,
    gdt: KvmDtable,
    idt: KvmDtable,
    cr0: u64,
    cr2: u64,
    cr3: u64,
    cr4: u64,
    cr8: u64,
    efer: u64,
    apic_base: u64,
    interrupt_bitmap: [u64; 4],
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct KvmRunHeader {
    request_interrupt_window: u8,
    immediate_exit: u8,
    padding1: [u8; 6],
    exit_reason: u32,
    ready_for_interrupt_injection: u8,
    if_flag: u8,
    flags: u16,
    cr8: u64,
    apic_base: u64,
    // Union payload starts at offset 32 (for KVM_EXIT_IO):
    io_direction: u8,
    io_size: u8,
    io_port: u16,
    io_count: u32,
    io_data_offset: u64,
}

#[cfg(target_os = "linux")]
pub fn run_kvm(mem: &GuestMemory, boot: &LoadedLinuxKernel) -> Result<(), String> {
    let kvm_file = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/kvm")
        .map_err(|e| format!("open /dev/kvm failed: {e}"))?;
    let kvm_fd = kvm_file.as_raw_fd();

    let api = unsafe { libc::ioctl(kvm_fd, KVM_GET_API_VERSION, 0) };
    if api != 12 {
        return Err(format!("unsupported KVM API version: {api}"));
    }

    let vm_fd = unsafe { libc::ioctl(kvm_fd, KVM_CREATE_VM, 0) };
    if vm_fd < 0 {
        return Err(format!("KVM_CREATE_VM failed: {}", std::io::Error::last_os_error()));
    }

    let region = KvmUserspaceMemoryRegion {
        slot: 0,
        flags: 0,
        guest_phys_addr: 0,
        memory_size: mem.size() as u64,
        userspace_addr: mem.host_ptr() as u64,
    };
    if unsafe { libc::ioctl(vm_fd, KVM_SET_USER_MEMORY_REGION, &region) } < 0 {
        unsafe { libc::close(vm_fd) };
        return Err(format!(
            "KVM_SET_USER_MEMORY_REGION failed: {}",
            std::io::Error::last_os_error()
        ));
    }

    let vcpu_fd = unsafe { libc::ioctl(vm_fd, KVM_CREATE_VCPU, 0) };
    if vcpu_fd < 0 {
        unsafe { libc::close(vm_fd) };
        return Err(format!(
            "KVM_CREATE_VCPU failed: {}",
            std::io::Error::last_os_error()
        ));
    }

    let mmap_size = unsafe { libc::ioctl(kvm_fd, KVM_GET_VCPU_MMAP_SIZE, 0) };
    let run_ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            mmap_size as usize,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            vcpu_fd,
            0,
        )
    };
    if run_ptr == libc::MAP_FAILED {
        unsafe {
            libc::close(vcpu_fd);
            libc::close(vm_fd);
        }
        return Err("mmap kvm_run failed".into());
    }

    // Configure 64-bit Long Mode special registers
    let mut sregs: KvmSregs = unsafe { std::mem::zeroed() };
    unsafe { libc::ioctl(vcpu_fd, KVM_GET_SREGS, &mut sregs) };
    sregs.cr3 = boot.pml4_cr3;
    sregs.cr4 = 1 << 5; // PAE
    sregs.cr0 = (1 << 0) | (1 << 1) | (1 << 4) | (1 << 5) | (1 << 16) | (1 << 31); // PE|MP|ET|NE|WP|PG
    sregs.efer = (1 << 8) | (1 << 10); // LME | LMA
    sregs.gdt = KvmDtable {
        base: boot.gdt_base,
        limit: boot.gdt_limit,
        padding: [0; 3],
    };
    let code_seg = KvmSegment {
        base: 0,
        limit: 0xFFFF_FFFF,
        selector: 0x08,
        type_: 0x0B,
        present: 1,
        dpl: 0,
        db: 0,
        s: 1,
        l: 1,
        g: 1,
        avl: 0,
        unusable: 0,
        padding: 0,
    };
    let data_seg = KvmSegment {
        base: 0,
        limit: 0xFFFF_FFFF,
        selector: 0x10,
        type_: 0x03,
        present: 1,
        dpl: 0,
        db: 1,
        s: 1,
        l: 0,
        g: 1,
        avl: 0,
        unusable: 0,
        padding: 0,
    };
    sregs.cs = code_seg;
    sregs.ds = data_seg;
    sregs.es = data_seg;
    sregs.fs = data_seg;
    sregs.gs = data_seg;
    sregs.ss = data_seg;
    unsafe { libc::ioctl(vcpu_fd, KVM_SET_SREGS, &sregs) };

    let mut regs: KvmRegs = KvmRegs::default();
    unsafe { libc::ioctl(vcpu_fd, KVM_GET_REGS, &mut regs) };
    regs.rip = boot.entry_rip;
    regs.rsi = boot.zero_page_rsi;
    regs.rflags = 0x2;
    unsafe { libc::ioctl(vcpu_fd, KVM_SET_REGS, &regs) };

    println!(
        "[nox-vm/kvm] Starting native Linux KVM vCPU (RIP={:#x}, RSI={:#x}, RAM={} MiB)",
        boot.entry_rip,
        boot.zero_page_rsi,
        mem.size() / (1024 * 1024)
    );

    let mut serial = Serial16550::default();
    let run_hdr = run_ptr as *mut KvmRunHeader;
    loop {
        let rc = unsafe { libc::ioctl(vcpu_fd, KVM_RUN, 0) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            eprintln!("[nox-vm/kvm] KVM_RUN error: {err}");
            break;
        }
        let exit = unsafe { (*run_hdr).exit_reason };
        match exit {
            KVM_EXIT_IO => unsafe {
                let dir = (*run_hdr).io_direction;
                let port = (*run_hdr).io_port;
                let data_ptr = (run_ptr as *mut u8).add((*run_hdr).io_data_offset as usize);
                if Serial16550::is_com1(port) {
                    if dir == KVM_EXIT_IO_OUT {
                        serial.write_port(port, *data_ptr);
                    } else if dir == KVM_EXIT_IO_IN {
                        *data_ptr = serial.read_port(port);
                    }
                } else if dir == KVM_EXIT_IO_IN {
                    *data_ptr = 0xFF;
                }
            },
            KVM_EXIT_HLT | KVM_EXIT_SHUTDOWN => {
                println!("\n[nox-vm/kvm] Guest halted cleanly (exit_reason={exit}).");
                break;
            }
            other => {
                println!("\n[nox-vm/kvm] VM exit reason {other}.");
                break;
            }
        }
    }

    unsafe {
        libc::munmap(run_ptr, mmap_size as usize);
        libc::close(vcpu_fd);
        libc::close(vm_fd);
    }
    Ok(())
}
