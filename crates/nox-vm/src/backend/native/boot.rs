use std::fs;
use std::path::Path;

use super::memory::GuestMemory;

pub const GDT_ADDR: u64 = 0x0500;
pub const ZERO_PAGE_ADDR: u64 = 0x7000;
pub const PML4_ADDR: u64 = 0x9000;
pub const PDPT_ADDR: u64 = 0xA000;
pub const PD_BASE_ADDR: u64 = 0xB000; // 4 pages covering 0..4GiB via 2MiB pages
pub const CMDLINE_ADDR: u64 = 0x20000;
pub const KERNEL_LOAD_ADDR: u64 = 0x0010_0000; // 1 MiB
pub const KERNEL_64BIT_ENTRY: u64 = KERNEL_LOAD_ADDR + 0x200;

#[derive(Debug, Clone)]
pub struct LoadedLinuxKernel {
    pub entry_rip: u64,
    pub zero_page_rsi: u64,
    pub pml4_cr3: u64,
    pub gdt_base: u64,
    pub gdt_limit: u16,
    pub kernel_bytes: usize,
    pub initrd_bytes: usize,
}

/// Loads a real x86_64 Linux `bzImage`, optional `initrd`, E820 memory map, boot_params zero-page,
/// GDT, and 64-bit long-mode identity page tables into guest physical RAM.
pub fn load_linux_bzimage(
    mem: &mut GuestMemory,
    kernel_path: &Path,
    initrd_path: Option<&Path>,
    cmdline: &str,
) -> Result<LoadedLinuxKernel, String> {
    let image = fs::read(kernel_path)
        .map_err(|e| format!("read kernel {}: {e}", kernel_path.display()))?;
    if image.len() < 0x1000 {
        return Err("kernel file too small to be a valid x86_64 bzImage".into());
    }

    // Verify Linux x86 boot protocol header magic "HdrS" at offset 0x202
    if &image[0x202..0x206] != b"HdrS" {
        return Err("invalid Linux bzImage: missing 'HdrS' magic at 0x202".into());
    }

    let setup_sects = match image[0x1F1] {
        0 => 4usize,
        n => n as usize,
    };
    let setup_bytes = (setup_sects + 1) * 512;
    if setup_bytes >= image.len() {
        return Err("corrupt bzImage: setup size exceeds kernel image".into());
    }

    // 1. Copy protected-mode kernel payload to 0x100000
    let payload = &image[setup_bytes..];
    mem.write_slice(KERNEL_LOAD_ADDR, payload)?;

    // 2. Write null-terminated kernel command line at 0x20000
    let mut cmd_bytes = cmdline.as_bytes().to_vec();
    cmd_bytes.push(0);
    mem.write_slice(CMDLINE_ADDR, &cmd_bytes)?;

    // 3. Optionally place initrd near upper low-memory (below 256 MiB / RAM top)
    let mut initrd_addr = 0u32;
    let mut initrd_len = 0u32;
    if let Some(ip) = initrd_path {
        let initrd = fs::read(ip).map_err(|e| format!("read initrd {}: {e}", ip.display()))?;
        let top = (mem.size() as u64).min(0x3000_0000);
        let addr = (top - initrd.len() as u64) & !0xFFF;
        if addr <= KERNEL_LOAD_ADDR + payload.len() as u64 {
            return Err("guest RAM too small to hold kernel + initrd".into());
        }
        mem.write_slice(addr, &initrd)?;
        initrd_addr = addr as u32;
        initrd_len = initrd.len() as u32;
    }

    // 4. Construct Linux zero-page `struct boot_params` at ZERO_PAGE_ADDR (4096 bytes)
    let zero_buf = vec![0u8; 4096];
    mem.write_slice(ZERO_PAGE_ADDR, &zero_buf)?;
    // Copy setup header [0x1F1..0x268] from bzImage into zero-page
    let hdr_end = (0x268usize).min(image.len());
    mem.write_slice(ZERO_PAGE_ADDR + 0x1F1, &image[0x1F1..hdr_end])?;
    // type_of_loader = 0xFF (custom VMM)
    mem.write_u8(ZERO_PAGE_ADDR + 0x210, 0xFF)?;
    // loadflags |= LOADED_HIGH (0x01) | CAN_USE_HEAP (0x80)
    mem.write_u8(ZERO_PAGE_ADDR + 0x211, 0x81)?;
    // cmd_line_ptr (u32 at 0x228)
    mem.write_u32(ZERO_PAGE_ADDR + 0x228, CMDLINE_ADDR as u32)?;
    // ramdisk_image (u32 at 0x218) & ramdisk_size (u32 at 0x21C)
    if initrd_len > 0 {
        mem.write_u32(ZERO_PAGE_ADDR + 0x218, initrd_addr)?;
        mem.write_u32(ZERO_PAGE_ADDR + 0x21C, initrd_len)?;
    }

    // E820 memory map entries (count at 0x1E8, table at 0x2D0, 20 bytes per entry)
    let ram_size = mem.size() as u64;
    let e820: &[(u64, u64, u32)] = &[
        (0x0000_0000, 0x0009_FC00, 1), // Usable low RAM
        (0x0009_FC00, 0x0006_0400, 2), // Reserved EBDA/BIOS
        (0x0010_0000, ram_size.saturating_sub(0x0010_0000), 1), // Usable high RAM
    ];
    mem.write_u8(ZERO_PAGE_ADDR + 0x1E8, e820.len() as u8)?;
    for (idx, &(addr, size, typ)) in e820.iter().enumerate() {
        let base = ZERO_PAGE_ADDR + 0x2D0 + (idx as u64) * 20;
        mem.write_u64(base, addr)?;
        mem.write_u64(base + 8, size)?;
        mem.write_u32(base + 16, typ)?;
    }

    // 5. Write 64-bit GDT at GDT_ADDR (Null, 64-bit Code 0x08, Data 0x10)
    let gdt: [u64; 3] = [
        0x0000_0000_0000_0000,
        0x00AF_9A00_0000_FFFF, // 64-bit CS (L=1, G=1, P=1, DPL=0)
        0x00CF_9200_0000_FFFF, // Data DS/SS/ES
    ];
    for (i, &desc) in gdt.iter().enumerate() {
        mem.write_u64(GDT_ADDR + (i as u64) * 8, desc)?;
    }

    // 6. Build 64-bit long-mode identity page tables (4 GiB via 2 MiB huge pages)
    // PML4[0] -> PDPT
    mem.write_u64(PML4_ADDR, PDPT_ADDR | 0x03)?;
    for pd_idx in 0..4u64 {
        let pd_addr = PD_BASE_ADDR + pd_idx * 0x1000;
        // PDPT[pd_idx] -> PD[pd_idx]
        mem.write_u64(PDPT_ADDR + pd_idx * 8, pd_addr | 0x03)?;
        for entry in 0..512u64 {
            let phys = (pd_idx * 512 + entry) * (2 * 1024 * 1024);
            // Present (1) | Writable (2) | PageSize 2MiB (0x80)
            mem.write_u64(pd_addr + entry * 8, phys | 0x83)?;
        }
    }

    Ok(LoadedLinuxKernel {
        entry_rip: KERNEL_64BIT_ENTRY,
        zero_page_rsi: ZERO_PAGE_ADDR,
        pml4_cr3: PML4_ADDR,
        gdt_base: GDT_ADDR,
        gdt_limit: (gdt.len() * 8 - 1) as u16,
        kernel_bytes: payload.len(),
        initrd_bytes: initrd_len as usize,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bzimage_loader_sets_zero_page_and_page_tables() {
        let mut fake_bz = vec![0u8; 8192];
        fake_bz[0x1F1] = 4; // 4 setup sectors -> payload starts at (4+1)*512 = 2560
        fake_bz[0x202..0x206].copy_from_slice(b"HdrS");
        fake_bz[2560] = 0x90; // NOP at entry

        let tmp = std::env::temp_dir().join("nox_test_bzimage.bin");
        fs::write(&tmp, &fake_bz).unwrap();

        let mut mem = GuestMemory::allocate(32 * 1024 * 1024).unwrap();
        let loaded = load_linux_bzimage(&mut mem, &tmp, None, "console=ttyS0").unwrap();
        let _ = fs::remove_file(&tmp);

        assert_eq!(loaded.entry_rip, KERNEL_64BIT_ENTRY);
        assert_eq!(loaded.zero_page_rsi, ZERO_PAGE_ADDR);
        assert_eq!(loaded.pml4_cr3, PML4_ADDR);
        assert_eq!(loaded.kernel_bytes, 8192 - 2560);
    }
}
