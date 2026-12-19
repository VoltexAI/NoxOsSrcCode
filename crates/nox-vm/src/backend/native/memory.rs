/// Page-aligned guest physical memory allocation backed by `mmap` (Linux) or `VirtualAlloc` (Windows).
pub struct GuestMemory {
    ptr: *mut u8,
    size: usize,
}

unsafe impl Send for GuestMemory {}

impl GuestMemory {
    pub fn allocate(size_bytes: usize) -> Result<Self, String> {
        let aligned = (size_bytes.max(16 * 1024 * 1024) + 0xFFF) & !0xFFF;

        #[cfg(target_os = "linux")]
        let ptr = unsafe {
            let p = libc::mmap(
                std::ptr::null_mut(),
                aligned,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            );
            if p == libc::MAP_FAILED {
                return Err(format!(
                    "mmap guest memory ({aligned} bytes) failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            p as *mut u8
        };

        #[cfg(target_os = "windows")]
        let ptr = unsafe {
            use windows_sys::Win32::System::Memory::{
                VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE,
            };
            let p = VirtualAlloc(
                std::ptr::null(),
                aligned,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            );
            if p.is_null() {
                return Err(format!("VirtualAlloc guest memory ({aligned} bytes) failed"));
            }
            p as *mut u8
        };

        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        let ptr = {
            let mut v = vec![0u8; aligned].into_boxed_slice();
            let p = v.as_mut_ptr();
            std::mem::forget(v);
            p
        };

        Ok(Self { ptr, size: aligned })
    }

    pub fn host_ptr(&self) -> *mut u8 {
        self.ptr
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn write_slice(&mut self, gpa: u64, data: &[u8]) -> Result<(), String> {
        let start = gpa as usize;
        let end = start
            .checked_add(data.len())
            .ok_or_else(|| "guest address overflow".to_string())?;
        if end > self.size {
            return Err(format!(
                "write out of guest RAM bounds: {end:#x} > {:#x}",
                self.size
            ));
        }
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr(), self.ptr.add(start), data.len());
        }
        Ok(())
    }

    pub fn write_u64(&mut self, gpa: u64, val: u64) -> Result<(), String> {
        self.write_slice(gpa, &val.to_le_bytes())
    }

    pub fn write_u32(&mut self, gpa: u64, val: u32) -> Result<(), String> {
        self.write_slice(gpa, &val.to_le_bytes())
    }

    #[allow(dead_code)]
    pub fn write_u16(&mut self, gpa: u64, val: u16) -> Result<(), String> {
        self.write_slice(gpa, &val.to_le_bytes())
    }

    pub fn write_u8(&mut self, gpa: u64, val: u8) -> Result<(), String> {
        self.write_slice(gpa, &[val])
    }
}

impl Drop for GuestMemory {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        unsafe {
            libc::munmap(self.ptr as *mut libc::c_void, self.size);
        }
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::System::Memory::{VirtualFree, MEM_RELEASE};
            VirtualFree(self.ptr as *mut _, 0, MEM_RELEASE);
        }
    }
}
