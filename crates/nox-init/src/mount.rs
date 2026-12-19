#[cfg(target_os = "linux")]
pub fn mount_early_filesystems() {
    use std::ffi::CString;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let mounts: &[(&str, &str, &str, libc::c_ulong, &str)] = &[
        ("proc", "/proc", "proc", 0, ""),
        ("sysfs", "/sys", "sysfs", 0, ""),
        ("devtmpfs", "/dev", "devtmpfs", 0, "mode=0755"),
        ("devpts", "/dev/pts", "devpts", 0, "gid=5,mode=0620"),
        ("tmpfs", "/dev/shm", "tmpfs", 0, "mode=1777"),
        ("tmpfs", "/run", "tmpfs", 0, "mode=0755"),
        ("tmpfs", "/tmp", "tmpfs", 0, "mode=1777"),
    ];

    for &(src, target, fstype, flags, data) in mounts {
        let _ = fs::create_dir_all(target);
        let c_src = CString::new(src).unwrap();
        let c_target = CString::new(target).unwrap();
        let c_fstype = CString::new(fstype).unwrap();
        let c_data = CString::new(data).unwrap();
        let data_ptr = if data.is_empty() {
            std::ptr::null()
        } else {
            c_data.as_ptr() as *const libc::c_void
        };
        let rc = unsafe {
            libc::mount(
                c_src.as_ptr(),
                c_target.as_ptr(),
                c_fstype.as_ptr(),
                flags,
                data_ptr,
            )
        };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            // EBUSY means already mounted by initramfs — expected and fine.
            if err.raw_os_error() != Some(libc::EBUSY) {
                eprintln!("[nox-init] mount {target} ({fstype}) warning: {err}");
            }
        }
    }

    // Remount root filesystem read-write
    let root = CString::new("/").unwrap();
    unsafe {
        libc::mount(
            std::ptr::null(),
            root.as_ptr(),
            std::ptr::null(),
            libc::MS_REMOUNT,
            std::ptr::null(),
        );
    }

    // Prepare standard runtime directories
    for (dir, mode) in &[
        ("/tmp", 0o1777u32),
        ("/tmp/.X11-unix", 0o1777u32),
        ("/tmp/.ICE-unix", 0o1777u32),
        ("/run/dbus", 0o755u32),
        ("/run/lock", 0o1777u32),
        ("/var/log/nox", 0o755u32),
    ] {
        let _ = fs::create_dir_all(dir);
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(*mode));
    }
}

#[cfg(not(target_os = "linux"))]
pub fn mount_early_filesystems() {}

#[cfg(target_os = "linux")]
pub fn set_system_hostname(name: &str) {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return;
    }
    unsafe {
        libc::sethostname(trimmed.as_ptr() as *const libc::c_char, trimmed.len());
    }
}

#[cfg(not(target_os = "linux"))]
pub fn set_system_hostname(_name: &str) {}
