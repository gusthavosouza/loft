//! The system's own counters of what was written to disk, for disk_writes.rs: the whole disk's, which is exact, and each
//! process's, which says who wrote. Reading them never writes to the disk.
//!
//! - macOS: the `Bytes (Write)` statistic of the block storage driver under the folder's volume, and
//!   `proc_pid_rusage` for a process.
//! - Linux: the sectors written in `/sys/block/<disk>/stat`, for every physical disk under the folder's volume (through
//!   LVM and dm-crypt), and `/proc/<pid>/io` for a process.
//! - Windows: `IOCTL_DISK_PERFORMANCE` on the physical disk under the folder's volume, which needs no administrator, and
//!   `GetProcessIoCounters` for a process, which counts what it sent to pipes and the network too.
//!
//! And the drive's own record of its wear ([`wear`]), on macOS only for now.

/// The disk under a folder, as the system counts it.
#[derive(Debug, Clone, PartialEq)]
pub struct Disk {
    /// Its name, so another disk's counter is never compared with it.
    pub name: String,
    /// Its size in bytes, when the system says.
    pub size: Option<u64>,
    /// The bytes written to it since `booted`, by every program.
    pub written: u64,
    /// When the machine started, in seconds since 1970, when the system says: the counter starts over there.
    /// It is worked out from the clock, so it moves when the clock is set.
    pub booted: Option<i64>,
    /// The system's id for this run of the machine, when it has one (Windows doesn't): the clock doesn't change it.
    pub boot: Option<String>,
}

/// What a drive says of its own life (its NVMe SMART / Health record): the SSD wear.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct Wear {
    /// The percentage of its rated life used, in whole points: past 100 once it outlived it.
    pub used: u8,
    /// The bytes written to it since it was new.
    pub written: u64,
}

impl Wear {
    /// From the record's bytes, as the NVMe specification lays them out. None for one that says nothing was ever
    /// written, which no drive in use says.
    #[cfg(any(target_os = "macos", test))]
    fn from_record(log: &[u8]) -> Option<Self> {
        /// The record counts in thousands of 512-byte sectors, whatever the drive's own.
        const UNIT: u128 = 512_000;
        let units = u128::from_le_bytes(log.get(48..64)?.try_into().ok()?);
        let written = u64::try_from(units.saturating_mul(UNIT)).unwrap_or(u64::MAX);
        (written > 0).then_some(Wear { used: log[5], written })
    }
}

/// One process's counter.
#[derive(Debug, Clone, Copy)]
pub struct Io {
    /// When it started, in the system's own unit, so a reused pid isn't taken for the same process.
    pub start: u64,
    /// The bytes it wrote since it started.
    pub written: u64,
    /// The process that started it. Only Linux needs it ([`PARENT_ADDS_CHILDREN`]): 0 elsewhere.
    pub parent: i32,
}

/// A process in the system's table: what says who it works for.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub pid: i32,
    /// The process that started it. On Unix the system's first one once that ended; Windows keeps its number, which
    /// another process may have by then.
    pub parent: i32,
    /// Its process group and session (Unix; 0 on Windows, which has jobs instead).
    #[cfg_attr(windows, allow(dead_code))]
    pub group: i32,
    #[cfg_attr(windows, allow(dead_code))]
    pub session: i32,
}

/// Whether a process's counter takes in its children's once they end, as Linux's does.
pub const PARENT_ADDS_CHILDREN: bool = cfg!(any(target_os = "linux", target_os = "android"));

#[cfg(target_os = "macos")]
pub use macos::{disk, process, table, wear};
#[cfg(windows)]
pub use windows::{disk, process, table};
#[cfg(all(unix, not(target_os = "macos")))]
pub use linux::{disk, process, table};

/// Linux gives the record to root alone, and Windows isn't read yet.
#[cfg(not(target_os = "macos"))]
pub fn wear(_: &std::path::Path) -> Option<Wear> {
    None
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::path::Path;

    use super::{Disk, Io, Row, Wear};

    /// Every process.
    pub fn table() -> Vec<Row> {
        pids().into_iter().filter_map(row).collect()
    }

    fn row(pid: i32) -> Option<Row> {
        // SAFETY: zeroes are a valid proc_bsdshortinfo.
        let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
        let size = size_of::<libc::proc_bsdshortinfo>() as i32;
        // SAFETY: a buffer of `size` bytes for the call to fill.
        let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDT_SHORTBSDINFO, 0, (&raw mut info).cast(), size) };
        (got == size).then(|| Row { pid, parent: info.pbsi_ppid as i32, group: info.pbsi_pgid as i32, session: unsafe { libc::getsid(pid) } })
    }

    /// Every process's pid.
    fn pids() -> Vec<i32> {
        let n = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        if n <= 0 {
            return vec![];
        }
        let mut pids = vec![0i32; n as usize + 64];
        let bytes = (pids.len() * size_of::<i32>()) as i32;
        let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) }.max(0) as usize;
        pids.truncate(n);
        pids
    }

    pub fn process(pid: i32) -> Option<Io> {
        let mut ri: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
        let ok = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, (&raw mut ri).cast()) } == 0;
        ok.then_some(Io { start: ri.ri_proc_start_abstime, written: ri.ri_diskio_byteswritten, parent: 0 })
    }

    type CFTypeRef = *const c_void;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFAllocatorDefault: CFTypeRef;
        fn CFStringCreateWithCString(alloc: CFTypeRef, s: *const c_char, enc: u32) -> CFTypeRef;
        fn CFDictionaryGetValue(d: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn CFNumberGetValue(n: CFTypeRef, kind: isize, out: *mut c_void) -> bool;
        fn CFRelease(t: CFTypeRef);
        fn CFUUIDCreateFromUUIDBytes(alloc: CFTypeRef, bytes: Uuid) -> CFTypeRef;
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOBSDNameMatching(port: u32, options: u32, name: *const c_char) -> CFTypeRef;
        fn IOServiceGetMatchingService(port: u32, matching: CFTypeRef) -> u32;
        fn IORegistryEntryGetParentEntry(entry: u32, plane: *const c_char, parent: *mut u32) -> i32;
        fn IORegistryEntryGetName(entry: u32, name: *mut c_char) -> i32;
        fn IORegistryEntryCreateCFProperty(entry: u32, key: CFTypeRef, alloc: CFTypeRef, options: u32) -> CFTypeRef;
        fn IOObjectConformsTo(o: u32, class: *const c_char) -> bool;
        fn IOObjectRelease(o: u32) -> i32;
        fn IOCreatePlugInInterfaceForService(service: u32, plugin: CFTypeRef, interface: CFTypeRef, out: *mut *mut *const Interface, score: *mut i32) -> i32;
        fn IODestroyPlugInInterface(plugin: *mut *const Interface) -> i32;
    }

    /// A CFUUIDBytes.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Uuid([u8; 16]);

    /// IOKit's NVMe SMART plug-in, the interface every plug-in has, and the one that reads the drive's record: what
    /// smartctl uses too.
    const SMART_PLUGIN: Uuid = Uuid(0xAA0FA6F9_C2D6_457F_B10B_59A13253292F_u128.to_be_bytes());
    const PLUGIN: Uuid = Uuid(0xC244E858_109C_11D4_91D4_0050E4C6426F_u128.to_be_bytes());
    const SMART: Uuid = Uuid(0xCCD1DB19_FD9A_4DAF_BF95_12454B230AB6_u128.to_be_bytes());

    /// The functions of a plug-in's interface up to the one that reads the record, which only [`SMART`]'s has there.
    #[repr(C)]
    struct Interface {
        reserved: *const c_void,
        query: unsafe extern "C" fn(*mut *const Interface, Uuid, *mut *mut *const Interface) -> i32,
        add_ref: unsafe extern "C" fn(*mut *const Interface) -> u32,
        release: unsafe extern "C" fn(*mut *const Interface) -> u32,
        version: u16,
        revision: u16,
        read: unsafe extern "C" fn(*mut *const Interface, *mut c_void) -> i32,
    }

    const UTF8: u32 = 0x0800_0100;
    const NUMBER_SINT64: isize = 4;

    fn cfstr(s: &str) -> CFTypeRef {
        let c = CString::new(s).unwrap();
        unsafe { CFStringCreateWithCString(kCFAllocatorDefault, c.as_ptr(), UTF8) }
    }

    /// The property `key` of `entry`, to release; null without one.
    fn property(entry: u32, key: &str) -> CFTypeRef {
        let key = cfstr(key);
        let v = unsafe { IORegistryEntryCreateCFProperty(entry, key, kCFAllocatorDefault, 0) };
        unsafe { CFRelease(key) };
        v
    }

    /// The number `n` is, when it's one and not negative.
    fn number(n: CFTypeRef) -> Option<u64> {
        let mut v: i64 = -1;
        let ok = !n.is_null() && unsafe { CFNumberGetValue(n, NUMBER_SINT64, (&raw mut v).cast()) };
        (ok && v >= 0).then_some(v as u64)
    }

    /// The name and size of the media `entry`.
    fn media(entry: u32) -> (String, Option<u64>) {
        // An io_name_t.
        let mut name = [0 as c_char; 128];
        let named = unsafe { IORegistryEntryGetName(entry, name.as_mut_ptr()) } == 0;
        let size = property(entry, "Size");
        let bytes = number(size);
        if !size.is_null() {
            unsafe { CFRelease(size) };
        }
        (if named { unsafe { CStr::from_ptr(name.as_ptr()) }.to_string_lossy().into_owned() } else { String::new() }, bytes)
    }

    /// The block storage driver above the volume `path` is on, to release, and the name and size of the media right
    /// under it, which is the whole disk.
    fn driver(path: &Path) -> Option<(u32, (String, Option<u64>))> {
        let c = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        let mut fs: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut fs) } != 0 {
            return None;
        }
        let from = unsafe { CStr::from_ptr(fs.f_mntfromname.as_ptr()) }.to_str().ok()?;
        let bsd = CString::new(from.strip_prefix("/dev/")?).ok()?;
        unsafe {
            let matching = IOBSDNameMatching(0, 0, bsd.as_ptr());
            if matching.is_null() {
                return None;
            }
            // It takes `matching`.
            let mut entry = IOServiceGetMatchingService(0, matching);
            if entry == 0 {
                return None;
            }
            let mut whole = (String::new(), None);
            while !IOObjectConformsTo(entry, c"IOBlockStorageDriver".as_ptr()) {
                if IOObjectConformsTo(entry, c"IOMedia".as_ptr()) {
                    whole = media(entry);
                }
                let mut parent = 0;
                let found = IORegistryEntryGetParentEntry(entry, c"IOService".as_ptr(), &mut parent) == 0;
                IOObjectRelease(entry);
                if !found {
                    return None;
                }
                entry = parent;
            }
            Some((entry, whole))
        }
    }

    /// The disk under the volume `path` is on: its driver counts its writes (an APFS container keeps statistics of its
    /// own, without them).
    pub fn disk(path: &Path) -> Option<Disk> {
        let (entry, whole) = driver(path)?;
        unsafe {
            let stats = property(entry, "Statistics");
            IOObjectRelease(entry);
            if stats.is_null() {
                return None;
            }
            let key = cfstr("Bytes (Write)");
            let written = number(CFDictionaryGetValue(stats, key));
            CFRelease(key);
            CFRelease(stats);
            Some(Disk { name: whole.0, size: whole.1, written: written?, booted: booted(), boot: boot() })
        }
    }

    /// The record of the drive the volume `path` is on, which any user may read. None for one without a record (USB
    /// disks, a virtual machine's) or that doesn't answer.
    pub fn wear(path: &Path) -> Option<Wear> {
        let (driver, _) = driver(path)?;
        let mut drive = 0;
        // SAFETY: `driver` is held; what each call gives is released once, here or in `record`.
        unsafe {
            let found = IORegistryEntryGetParentEntry(driver, c"IOService".as_ptr(), &mut drive) == 0;
            IOObjectRelease(driver);
            if !found {
                return None;
            }
            let wear = record(drive);
            IOObjectRelease(drive);
            wear
        }
    }

    /// The record of `drive`, through the plug-in it names for it.
    unsafe fn record(drive: u32) -> Option<Wear> {
        unsafe {
            let (kind, interface) = (CFUUIDCreateFromUUIDBytes(kCFAllocatorDefault, SMART_PLUGIN), CFUUIDCreateFromUUIDBytes(kCFAllocatorDefault, PLUGIN));
            let (mut plugin, mut score) = (std::ptr::null_mut(), 0);
            let made = IOCreatePlugInInterfaceForService(drive, kind, interface, &mut plugin, &mut score) == 0;
            CFRelease(kind);
            CFRelease(interface);
            if !made || plugin.is_null() {
                return None;
            }
            let mut smart = std::ptr::null_mut();
            let mut wear = None;
            if ((**plugin).query)(plugin, SMART, &mut smart) == 0 && !smart.is_null() {
                // The record takes 512 bytes; a page leaves room for a longer one.
                let mut log = [0u8; 4096];
                if ((**smart).read)(smart, log.as_mut_ptr().cast()) == 0 {
                    wear = Wear::from_record(&log);
                }
                ((**smart).release)(smart);
            }
            IODestroyPlugInInterface(plugin);
            wear
        }
    }

    fn booted() -> Option<i64> {
        let mut at: libc::timeval = unsafe { std::mem::zeroed() };
        let mut len = size_of::<libc::timeval>();
        let ok = unsafe { libc::sysctlbyname(c"kern.boottime".as_ptr(), (&raw mut at).cast(), &mut len, std::ptr::null_mut(), 0) } == 0;
        ok.then_some(at.tv_sec)
    }

    fn boot() -> Option<String> {
        // A UUID and its NUL.
        let mut id = [0u8; 64];
        let mut len = id.len();
        let ok = unsafe { libc::sysctlbyname(c"kern.bootsessionuuid".as_ptr(), id.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) } == 0;
        let id = CStr::from_bytes_until_nul(&id).ok()?.to_str().ok()?;
        (ok && !id.is_empty()).then(|| id.to_string())
    }
}

// Linux uses it; every Unix tests it, on files laid out as Linux's.
#[cfg(all(unix, any(not(target_os = "macos"), test)))]
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod linux {
    use std::collections::BTreeSet;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    use super::{Disk, Io, Row};

    /// The kernel counts in sectors of this size, whatever the disk's own.
    const SECTOR: u64 = 512;

    /// Every process.
    pub fn table() -> Vec<Row> {
        let Ok(dir) = std::fs::read_dir("/proc") else { return vec![] };
        let pids = dir.flatten().filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok());
        pids.filter_map(|pid| row(pid, &std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)).collect()
    }

    /// Process `pid`, from its `stat`.
    pub(super) fn row(pid: i32, stat: &str) -> Option<Row> {
        let mut rest = after_name(stat)?.skip(1).map(|f| f.parse().ok());
        Some(Row { pid, parent: rest.next()??, group: rest.next()??, session: rest.next()?? })
    }

    /// The fields of a `stat` after the process's name, which is in parentheses and may hold spaces and parentheses:
    /// the state, the parent, the group, the session, …, and as the 20th the start time.
    fn after_name(stat: &str) -> Option<impl Iterator<Item = &str>> {
        Some(stat.rsplit_once(')')?.1.split_whitespace())
    }

    pub fn process(pid: i32) -> Option<Io> {
        let dir = Path::new("/proc").join(pid.to_string());
        io(&std::fs::read_to_string(dir.join("stat")).ok()?, &std::fs::read_to_string(dir.join("io")).ok()?)
    }

    /// A process's counter, from its `stat` and `io`.
    pub(super) fn io(stat: &str, io: &str) -> Option<Io> {
        let rest: Vec<&str> = after_name(stat)?.collect();
        let written = io.lines().find_map(|l| l.strip_prefix("write_bytes:"))?.trim().parse().ok()?;
        Some(Io { start: rest.get(19)?.parse().ok()?, written, parent: rest.get(1)?.parse().ok()? })
    }

    pub fn disk(path: &Path) -> Option<Disk> {
        disk_in(Path::new("/"), path, std::fs::metadata(path).ok()?.dev())
    }

    /// The disk under `path`, whose device is `dev`, with `/sys` and `/proc` read under `root`.
    pub(super) fn disk_in(root: &Path, path: &Path, dev: u64) -> Option<Disk> {
        let by_number = root.join(format!("sys/dev/block/{}:{}", libc::major(dev as _), libc::minor(dev as _)));
        // Btrfs gives a volume a device number of its own, no block device's: the mount says which device it is on.
        let device = if by_number.exists() { by_number } else { root.join("sys/class/block").join(source(&std::fs::read_to_string(root.join("proc/self/mountinfo")).ok()?, path)?) };
        let mut disks = BTreeSet::new();
        physical(&device, &mut disks);
        // Several, under a RAID or a volume over two: together they are the disk.
        let (mut written, mut size, mut names) = (0, Some(0), vec![]);
        for d in &disks {
            let stat = std::fs::read_to_string(d.join("stat")).ok()?;
            written += stat.split_whitespace().nth(6)?.parse::<u64>().ok()? * SECTOR;
            let sectors = std::fs::read_to_string(d.join("size")).ok().and_then(|s| s.trim().parse::<u64>().ok());
            size = size.zip(sectors).map(|(a, b)| a + b * SECTOR);
            names.push(d.file_name()?.to_string_lossy().into_owned());
        }
        let booted = std::fs::read_to_string(root.join("proc/stat")).ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("btime "))?.trim().parse().ok());
        let boot = std::fs::read_to_string(root.join("proc/sys/kernel/random/boot_id")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        (!disks.is_empty()).then(|| Disk { name: names.join("+"), size, written, booted, boot })
    }

    /// The physical disks under the block device `device` (its folder in /sys): the disk a partition is on, and those
    /// under a mapped device (LVM, dm-crypt, RAID).
    fn physical(device: &Path, disks: &mut BTreeSet<PathBuf>) {
        let Ok(mut dir) = device.canonicalize() else { return };
        if dir.join("partition").exists() {
            dir.pop();
        }
        let under: Vec<PathBuf> = std::fs::read_dir(dir.join("slaves")).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        if under.is_empty() {
            disks.insert(dir);
        }
        for d in under {
            physical(&d, disks);
        }
    }

    /// The block device `path` is mounted from, by its name in /sys, from the text of `/proc/self/mountinfo`.
    fn source(mountinfo: &str, path: &Path) -> Option<std::ffi::OsString> {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let on = |l: &str| {
            let (mount, from) = l.split_once(" - ")?;
            // It writes a space in a path as \040.
            let point = PathBuf::from(mount.split(' ').nth(4)?.replace("\\040", " "));
            path.starts_with(&point).then(|| (point.components().count(), from.split(' ').nth(1).unwrap_or_default().to_string()))
        };
        // The deepest mount holds it, and of two on one folder the last covers the other.
        let (_, device) = mountinfo.lines().filter_map(on).max_by_key(|m| m.0)?;
        let device = Some(PathBuf::from(device)).filter(|d| d.starts_with("/dev"))?;
        // A mapped device's name (/dev/mapper/root) links to the kernel's (/dev/dm-0).
        device.canonicalize().unwrap_or(device).file_name().map(Into::into)
    }
}

#[cfg(windows)]
mod windows {
    use std::path::Path;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW, OPEN_EXISTING};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{DISK_GEOMETRY_EX, DISK_PERFORMANCE, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, IOCTL_DISK_PERFORMANCE, IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER};
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    use windows_sys::Win32::System::Threading::{GetProcessIoCounters, GetProcessTimes, IO_COUNTERS, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    use super::{Disk, Io, Row};

    /// Every process.
    pub fn table() -> Vec<Row> {
        crate::job::parents().into_iter().map(|(pid, parent)| Row { pid: pid as i32, parent: parent as i32, group: 0, session: 0 }).collect()
    }

    /// A handle, closed when dropped.
    struct Handle(HANDLE);

    impl Handle {
        fn new(h: HANDLE) -> Option<Self> {
            (!h.is_null() && h != INVALID_HANDLE_VALUE).then_some(Handle(h))
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle is open (`new` refuses the invalid ones) and only this owner closes it.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub fn process(pid: i32) -> Option<Io> {
        // SAFETY: no pointers; the handle is closed when dropped.
        let p = Handle::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32) })?;
        let (mut created, mut exited, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let mut io = IO_COUNTERS::default();
        // SAFETY: a handle opened for limited queries, and out pointers.
        let ok = unsafe { GetProcessTimes(p.0, &mut created, &mut exited, &mut kernel, &mut user) != 0 && GetProcessIoCounters(p.0, &mut io) != 0 };
        ok.then(|| Io { start: ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64, written: io.WriteTransferCount, parent: 0 })
    }

    /// Opens the device `name` for questions that need no access to what it holds, so no administrator either.
    fn open(name: &[u16]) -> Option<Handle> {
        // SAFETY: a NUL-terminated name; the handle is closed when dropped.
        Handle::new(unsafe { CreateFileW(name.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut()) })
    }

    /// What the device answers to `code`, a question with no input whose answer is a `T`.
    fn ask<T: Default>(device: &Handle, code: u32) -> Option<T> {
        let (mut out, mut got) = (T::default(), 0u32);
        // SAFETY: an open device, and an out buffer of the size given.
        let ok = unsafe { DeviceIoControl(device.0, code, null(), 0, (&raw mut out).cast(), size_of::<T>() as u32, &mut got, null_mut()) };
        (ok != 0).then_some(out)
    }

    /// The physical disk under the volume `path` is on. A volume over several disks has no single one: its own counter
    /// stands for them.
    pub fn disk(path: &Path) -> Option<Disk> {
        let (path, mut mount, mut volume) = (crate::sys::wide(path.as_os_str()), [0u16; 1024], [0u16; 64]);
        // SAFETY: NUL-terminated paths and out buffers of the sizes given.
        let ok = unsafe { GetVolumePathNameW(path.as_ptr(), mount.as_mut_ptr(), mount.len() as u32) != 0 && GetVolumeNameForVolumeMountPointW(mount.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) != 0 };
        if !ok {
            return None;
        }
        // `\\?\Volume{…}\` is the volume's root folder; without the last backslash, the volume itself.
        let len = volume.iter().position(|&c| c == 0)?;
        volume[len.checked_sub(1)?] = 0;
        let volume_name = String::from_utf16_lossy(&volume[..len - 1]);
        let volume = open(&volume)?;
        let on = ask::<STORAGE_DEVICE_NUMBER>(&volume, IOCTL_STORAGE_GET_DEVICE_NUMBER).map(|n| format!(r"\\.\PhysicalDrive{}", n.DeviceNumber));
        let (name, device) = match on.and_then(|n| Some((open(&crate::sys::wide(n.as_ref()))?, n))) {
            Some((d, n)) => (n, d),
            None => (volume_name, volume),
        };
        let written = ask::<DISK_PERFORMANCE>(&device, IOCTL_DISK_PERFORMANCE)?.BytesWritten;
        let size = ask::<DISK_GEOMETRY_EX>(&device, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX).and_then(|g| u64::try_from(g.DiskSize).ok());
        // SAFETY: no arguments.
        let up = unsafe { GetTickCount64() } / 1000;
        Some(Disk { name, size, written: u64::try_from(written).ok()?, booted: Some(chrono::Utc::now().timestamp() - up as i64), boot: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the machine that runs the tests, the counters read real values: the disk under this folder, and this process.
    #[test]
    fn reads_the_disk_under_a_folder_and_this_process() {
        let me = process(std::process::id() as i32).expect("this process's counter");
        assert!(me.start > 0);
        // The checkout: the temp folder may be in memory (tmpfs).
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        // A container's root (overlayfs) is on no block device: nothing to read there.
        if cfg!(target_os = "linux") && std::path::Path::new("/.dockerenv").exists() {
            return;
        }
        let d = disk(dir).expect("the disk's counter");
        assert!(d.written > 0 && !d.name.is_empty(), "{d:?}");
        assert!(d.size.is_some_and(|s| s > 1_000_000_000), "{d:?}");
        assert!(d.booted.is_some_and(|b| b > 0 && b <= chrono::Utc::now().timestamp()), "{d:?}");
        assert_eq!(d.boot.is_some(), cfg!(unix), "{d:?}");
        assert_eq!(disk(dir).unwrap().boot, d.boot, "the same until the machine restarts");
        assert!(disk(dir).unwrap().written >= d.written, "it only grows");
    }

    #[test]
    fn the_wear_is_read_from_the_drives_record() {
        // As an M5's 500 GB drive answered on 2026-12-23, with 7 % used.
        let mut log = [0u8; 512];
        log[1..6].copy_from_slice(&[0x48, 0x01, 100, 99, 7]);
        log[32..48].copy_from_slice(&53_966_635u128.to_le_bytes());
        log[48..64].copy_from_slice(&43_512_014u128.to_le_bytes());
        assert_eq!(Wear::from_record(&log), Some(Wear { used: 7, written: 22_278_151_168_000 }));
        assert_eq!(Wear::from_record(&[0; 512]), None, "a drive that says nothing");
        assert_eq!(Wear::from_record(&log[..60]), None, "half a record");
        log[48..64].copy_from_slice(&u128::MAX.to_le_bytes());
        assert_eq!(Wear::from_record(&log).unwrap().written, u64::MAX, "nonsense doesn't overflow");
    }

    /// On this machine's own drive, without a password. A virtual Mac's (GitHub's) has no record, nor has a folder that
    /// isn't there.
    #[test]
    fn reading_the_wear_gives_a_record_or_nothing() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        if let Some(w) = wear(dir) {
            assert!(cfg!(target_os = "macos") && w.written > 0, "{w:?}");
            assert!(wear(dir).unwrap().written >= w.written, "it only grows");
        }
        assert_eq!(wear(&dir.join("not/there")), None);
    }

    /// Files laid out as Linux's /sys and /proc under a folder, for [`linux::disk_in`].
    #[cfg(unix)]
    struct Sys(crate::testdir::TempDir);

    #[cfg(unix)]
    impl Sys {
        fn new() -> Sys {
            let s = Sys(crate::testdir::TempDir::new("disk-sys"));
            s.file("proc/stat", "cpu  1 2 3\nbtime 1766300000\nprocesses 9\n");
            s.file("proc/sys/kernel/random/boot_id", "6f1c2d4e-0000-4000-8000-1234567890ab\n");
            for d in ["sys/dev/block", "sys/class/block"] {
                std::fs::create_dir_all(s.0.join(d)).unwrap();
            }
            s
        }

        fn file(&self, path: &str, text: &str) {
            let p = self.0.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        /// A block device at `path` under /sys/devices, numbered `number`, with its sectors written and its size.
        fn device(&self, path: &str, number: &str, written: u64, size: u64) {
            let dir = format!("sys/devices/{path}");
            self.file(&format!("{dir}/stat"), &format!("  4021 11 88 7 900 12 {written} 55 0 61 72 0 0 0 0 3 4\n"));
            self.file(&format!("{dir}/size"), &format!("{size}\n"));
            let name = path.rsplit('/').next().unwrap();
            for link in [format!("sys/dev/block/{number}"), format!("sys/class/block/{name}")] {
                std::os::unix::fs::symlink(self.0.join(&dir), self.0.join(link)).unwrap();
            }
        }

        fn disk(&self, path: &str, major: u32, minor: u32) -> Option<Disk> {
            linux::disk_in(&self.0, std::path::Path::new(path), libc::makedev(major as _, minor as _) as u64)
        }
    }

    #[cfg(unix)]
    #[test]
    fn on_linux_a_partitions_writes_are_its_whole_disks() {
        let s = Sys::new();
        s.device("pci0/sda", "8:0", 2_000, 1_000_000);
        s.device("pci0/sda/sda2", "8:2", 500, 900_000);
        s.file("sys/devices/pci0/sda/sda2/partition", "2\n");
        let want = Disk { name: "sda".into(), size: Some(512_000_000), written: 1_024_000, booted: Some(1_766_300_000), boot: Some("6f1c2d4e-0000-4000-8000-1234567890ab".into()) };
        assert_eq!(s.disk("/home/leo", 8, 2), Some(want));
        assert_eq!(s.disk("/home/leo", 7, 7), None, "no such device, and no mounts to look in");
    }

    #[cfg(unix)]
    #[test]
    fn on_linux_an_encrypted_or_mapped_volume_counts_the_disks_under_it() {
        let s = Sys::new();
        for (disk, n, written) in [("sda", 0, 10), ("sdb", 16, 30)] {
            s.device(&format!("pci0/{disk}"), &format!("8:{n}"), written, 100);
            s.device(&format!("pci0/{disk}/{disk}1"), &format!("8:{}", n + 1), 1, 90);
            s.file(&format!("sys/devices/pci0/{disk}/{disk}1/partition"), "1\n");
        }
        // LVM over both, and dm-crypt over that.
        s.device("virtual/block/dm-0", "253:0", 7, 180);
        s.device("virtual/block/dm-1", "253:1", 7, 180);
        for (over, under) in [("dm-0", "pci0/sda/sda1"), ("dm-0", "pci0/sdb/sdb1"), ("dm-1", "virtual/block/dm-0")] {
            let slaves = s.0.join(format!("sys/devices/virtual/block/{over}/slaves"));
            std::fs::create_dir_all(&slaves).unwrap();
            std::os::unix::fs::symlink(s.0.join(format!("sys/devices/{under}")), slaves.join(under.rsplit('/').next().unwrap())).unwrap();
        }
        let d = s.disk("/home/leo", 253, 1).unwrap();
        assert_eq!((d.name.as_str(), d.written, d.size), ("sda+sdb", 40 * 512, Some(200 * 512)));
    }

    #[cfg(unix)]
    #[test]
    fn on_linux_a_volume_with_no_block_devices_number_is_found_by_its_mount() {
        let s = Sys::new();
        s.device("pci0/vda", "252:0", 11, 100);
        s.device("pci0/vdb", "252:16", 22, 100);
        s.file("proc/self/mountinfo", "22 1 0:20 / / rw - btrfs /dev/vda rw\n30 22 0:21 /@data /my\\040data rw shared:1 - btrfs /dev/vdb rw\n31 22 0:5 / /proc rw - proc proc rw\n");
        assert_eq!(s.disk("/my data/loft", 0, 21).unwrap().name, "vdb");
        assert_eq!(s.disk("/home", 0, 20).unwrap().name, "vda");
        assert_eq!(s.disk("/proc/1", 0, 5), None, "not on a disk");
    }

    #[cfg(unix)]
    #[test]
    fn on_linux_a_processs_counter_is_read_whatever_its_name() {
        let stat = "4242 (a) b (c) S 41 4242 4242 0 -1 4194304 1 2 3 4 5 6 7 8 20 0 9 0 987654 1000 22 18446744073709551615";
        let got = linux::io(stat, "rchar: 1\nwchar: 99\nread_bytes: 5\nwrite_bytes: 8192\ncancelled_write_bytes: 3\n").unwrap();
        assert_eq!((got.start, got.written, got.parent), (987_654, 8192, 41));
        let row = linux::row(4242, "4242 (a) b (c) S 41 40 39 0 -1 4194304").unwrap();
        assert_eq!((row.pid, row.parent, row.group, row.session), (4242, 41, 40, 39));
    }

    #[test]
    fn the_table_has_this_process_and_a_child_of_it() {
        let mut child = crate::sys::command(if cfg!(windows) { "ping" } else { "sleep" }).args(if cfg!(windows) { &["-n", "60", "127.0.0.1"][..] } else { &["60"] }).stdout(std::process::Stdio::null()).spawn().unwrap();
        let table = table();
        let (me, kid) = (std::process::id() as i32, child.id() as i32);
        let row = table.iter().find(|r| r.pid == kid).copied();
        let _ = child.kill();
        let _ = child.wait();
        assert!(table.iter().any(|r| r.pid == me));
        assert_eq!(row.expect("the child").parent, me);
        #[cfg(unix)]
        assert_eq!((row.unwrap().group, row.unwrap().session), unsafe { (libc::getpgid(0), libc::getsid(0)) });
    }
}
