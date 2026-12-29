//! Resolve only the current display's local IBus socket. The session
//! bus can answer GetMachineId without our reading a system file.
fn filename(machine: &str, x11: &str, wayland: &str) -> Option<String> {
    fn part(s: &str) -> bool {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }
    if machine.len() != 32 || !machine.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let (host, display) = if !wayland.is_empty() {
        ("unix", wayland)
    } else {
        let (host, screen) = x11.split_once(':')?;
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let number = match screen.split_once('.') {
            Some((number, suffix)) if digits(suffix) => number,
            Some(_) => return None,
            None => screen,
        };
        if !digits(number) {
            return None;
        }
        (if host.is_empty() { "unix" } else { host }, number)
    };
    (part(host) && part(display)).then(|| format!("{machine}-{host}-{display}"))
}

fn parse(contents: &str, alive: impl FnOnce(i32) -> bool) -> Option<&str> {
    let mut address = None;
    let mut pid = None;
    for line in contents.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once('=')?;
        match key {
            "IBUS_ADDRESS" if address.is_none() => address = Some(value),
            "IBUS_DAEMON_PID" if pid.is_none() => pid = Some(value.parse::<i32>().ok()?),
            _ => return None,
        }
    }
    let pid = pid?;
    let address = address?;
    let socket = address
        .strip_prefix("unix:path=/")
        .or_else(|| address.strip_prefix("unix:abstract="))?;
    if socket.is_empty()
        || socket.starts_with(',')
        || address.contains(';')
        || address
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
        || pid <= 0
        || !alive(pid)
    {
        return None;
    }
    Some(address)
}

#[cfg(target_os = "linux")]
pub(super) fn desktop(machine: &str) -> Option<String> {
    use std::env;
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::path::PathBuf;

    fn child(dir: &File, name: &str, flags: i32) -> Option<File> {
        let component = std::ffi::CString::new(name).ok()?;
        // SAFETY: the directory and single NUL-terminated component live
        // through openat. The descriptor, if valid, is newly owned.
        let fd = unsafe {
            libc::openat(
                dir.as_raw_fd(),
                component.as_ptr(),
                flags | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            )
        };
        (fd >= 0).then(|| unsafe { File::from_raw_fd(fd) })
    }
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".config"))
        })?;
    let name = filename(
        machine,
        &env::var("DISPLAY").unwrap_or_default(),
        &env::var("WAYLAND_DISPLAY").unwrap_or_default(),
    )?;
    let config = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NONBLOCK)
        .open(root)
        .ok()?;
    let dir = child(&config, "ibus", libc::O_DIRECTORY)?;
    let bus = child(&dir, "bus", libc::O_DIRECTORY)?;
    let file = child(&bus, &name, libc::O_RDONLY)?;
    let meta = file.metadata().ok()?;
    // SAFETY: geteuid takes no arguments. Signal zero only checks the
    // existence of the positive process ID, without sending a signal.
    if !meta.is_file() || meta.nlink() != 1 || meta.uid() != unsafe { libc::geteuid() } {
        return None;
    }
    let mut contents = String::new();
    file.take(4097).read_to_string(&mut contents).ok()?;
    if contents.len() > 4096 {
        return None;
    }
    parse(&contents, |pid| unsafe { libc::kill(pid, 0) == 0 }).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ibus_filename_never_selects_another_directory() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(filename(id, ":99.0", "").unwrap(), format!("{id}-unix-99"));
        assert_eq!(
            filename(id, "desktop:1", "").unwrap(),
            format!("{id}-desktop-1")
        );
        assert_eq!(
            filename(id, ":1", "wayland-0").unwrap(),
            format!("{id}-unix-wayland-0")
        );
        for (machine, x, wayland) in [
            ("bad", ":0", ""),
            (id, "../:0", ""),
            (id, ":99.0/elsewhere", ""),
            (id, ":0", "/other"),
            (id, ":", ""),
        ] {
            assert!(filename(machine, x, wayland).is_none());
        }
    }

    #[test]
    fn ibus_file_requires_a_live_daemon_and_one_local_socket() {
        let good = "# IBus\nIBUS_ADDRESS=unix:abstract=/tmp/example,guid=123\nIBUS_DAEMON_PID=42\n";
        assert_eq!(
            parse(good, |p| p == 42),
            Some("unix:abstract=/tmp/example,guid=123")
        );
        assert_eq!(parse(good, |_| false), None);
        for bad in [
            "".into(),
            good.replace("42", "-1"),
            good.replace("42", "0"),
            good.replace("unix:abstract=", "tcp:host="),
            good.replace("guid=123", "guid=x;unix:path=/other"),
            good.repeat(2),
            good.replace("PID", "MISSING"),
        ] {
            assert!(parse(&bad, |_| true).is_none(), "{bad}");
        }
    }
}
