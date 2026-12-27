//! How far this computer's clock is from UTC.

/// How many seconds local time is ahead of UTC now, daylight saving time
/// included. Zero when the system doesn't say it.
pub fn utc_offset_seconds() -> i32 {
    #[cfg(target_os = "windows")]
    {
        windows_offset()
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_secs() as i64);
        std::fs::read("/etc/localtime")
            .ok()
            .and_then(|file| offset_in(&file, now))
            .unwrap_or(0)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    0
}

#[cfg(target_os = "windows")]
fn windows_offset() -> i32 {
    use windows_sys::Win32::System::Time::{
        GetTimeZoneInformation, TIME_ZONE_ID_INVALID, TIME_ZONE_INFORMATION,
    };
    /// `TIME_ZONE_ID_STANDARD` and `TIME_ZONE_ID_DAYLIGHT`.
    const STANDARD: u32 = 1;
    const DAYLIGHT: u32 = 2;
    let mut zone = TIME_ZONE_INFORMATION::default();
    // SAFETY: the call fills the structure it is given.
    let season = unsafe { GetTimeZoneInformation(&mut zone) };
    if season == TIME_ZONE_ID_INVALID {
        return 0;
    }
    let extra = match season {
        STANDARD => zone.StandardBias,
        DAYLIGHT => zone.DaylightBias,
        _ => 0,
    };
    -60 * (zone.Bias + extra)
}

/// The offset at `now` in a time zone file (RFC 9636), from the 64-bit data
/// of a file of version 2 or later. A time after the last transition has the
/// offset of that transition: the rule at the end of the file isn't read.
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn offset_in(file: &[u8], now: i64) -> Option<i32> {
    /// The counts of a header, in the file's order.
    struct Header {
        utc: usize,
        standard: usize,
        leaps: usize,
        times: usize,
        types: usize,
        letters: usize,
    }
    const HEADER: usize = 44;
    let header = |at: usize| -> Option<Header> {
        let bytes = file.get(at..at + HEADER)?;
        let count = |index: usize| {
            let from = 20 + index * 4;
            Some(u32::from_be_bytes(bytes[from..from + 4].try_into().ok()?) as usize)
        };
        (&bytes[..4] == b"TZif").then_some(())?;
        Some(Header {
            utc: count(0)?,
            standard: count(1)?,
            leaps: count(2)?,
            times: count(3)?,
            types: count(4)?,
            letters: count(5)?,
        })
    };
    let first = header(0)?;
    if *file.get(4)? < b'2' {
        return None;
    }
    let skipped = first.times * 5
        + first.types * 6
        + first.letters
        + first.leaps * 8
        + first.standard
        + first.utc;
    let start = HEADER + skipped;
    let second = header(start)?;
    let times = start + HEADER;
    let indices = times + second.times * 8;
    let types = indices + second.times;
    let mut index = 0;
    for transition in 0..second.times {
        let at = times + transition * 8;
        if i64::from_be_bytes(file.get(at..at + 8)?.try_into().ok()?) > now {
            break;
        }
        index = usize::from(*file.get(indices + transition)?);
    }
    let at = types + index * 6;
    Some(i32::from_be_bytes(file.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::offset_in;

    #[test]
    fn a_time_zone_file_gives_the_offset_at_a_time() {
        let header = |times: u32, types: u32| {
            let mut bytes = b"TZif2".to_vec();
            bytes.extend([0; 15]);
            for count in [0, 0, 0, times, types, 4] {
                bytes.extend(count.to_be_bytes());
            }
            bytes
        };
        let mut file = header(0, 1);
        file.extend([0; 6]);
        file.extend(b"UTC\0");
        file.extend(header(2, 2));
        for time in [1000_i64, 2000] {
            file.extend(time.to_be_bytes());
        }
        file.extend([1, 0]);
        for offset in [3600_i32, 7200] {
            file.extend(offset.to_be_bytes());
            file.extend([0, 0]);
        }
        file.extend(b"CET\0");
        assert_eq!(offset_in(&file, 0), Some(3600));
        assert_eq!(offset_in(&file, 1500), Some(7200));
        assert_eq!(offset_in(&file, 2500), Some(3600));
        assert_eq!(offset_in(b"nonsense", 0), None);
    }
}
