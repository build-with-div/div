//! The system's time zone, by its IANA name.

/// The IANA name of the system's time zone, such as `Europe/Stockholm`, or
/// `None` when the system does not say one.
///
/// Linux and macOS read `TZ`, then the zone `/etc/localtime` links to. Windows
/// has names of its own; its ICU maps them, with the user's region.
pub fn system_time_zone() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        windows::time_zone()
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let variable = std::env::var_os("TZ");
        unix_time_zone(
            variable
                .as_ref()
                .map(|value| value.to_string_lossy())
                .as_deref(),
            || std::fs::canonicalize("/etc/localtime").ok(),
            |name| {
                std::path::Path::new("/usr/share/zoneinfo")
                    .join(name)
                    .is_file()
            },
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// The zone `TZ` names (POSIX: a leading `:` leaves the rest to the system,
/// which reads it as a file under the zone database), or the zone file
/// `/etc/localtime` is.
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn unix_time_zone(
    variable: Option<&str>,
    localtime: impl FnOnce() -> Option<std::path::PathBuf>,
    exists: impl Fn(&str) -> bool,
) -> Option<String> {
    if let Some(value) = variable {
        let value = value.strip_prefix(':').unwrap_or(value);
        // Empty means UTC, as the C library reads it.
        if value.is_empty() {
            return Some("UTC".to_owned());
        }
        let name = zone_of_path(value).unwrap_or(value);
        return (is_zone_name(name) && exists(name)).then(|| name.to_owned());
    }
    let file = localtime()?;
    let name = zone_of_path(file.to_str()?)?;
    is_zone_name(name).then(|| name.to_owned())
}

/// The part of a zone file's path below the zone database.
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn zone_of_path(path: &str) -> Option<&str> {
    let (_, name) = path.split_once("/zoneinfo/")?;
    // Two sets of the same zones: without and with leap seconds.
    Some(
        name.strip_prefix("posix/")
            .or_else(|| name.strip_prefix("right/"))
            .unwrap_or(name),
    )
}

/// Whether `name` has the form of a zone name, and is not a path elsewhere.
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn is_zone_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'+'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Intl.DateTimeFormat().resolvedOptions().timeZone` of the pinned
    /// Chrome under each `TZ`, from `capture_app_services_oracle.py`.
    const ORACLE: &str =
        include_str!("../../../tests/fidelity/fixtures/app-services-v1/time-zone-linux.json");

    /// Where Chrome says another name for the same `TZ`, and why.
    const KNOWN_DIFFERENCES: [(&str, Option<&str>); 9] = [
        // Chrome has the older of two names for a zone, or a city of it.
        ("Asia/Kolkata", Some("Asia/Kolkata")),
        (
            "America/Argentina/Buenos_Aires",
            Some("America/Argentina/Buenos_Aires"),
        ),
        ("EST5EDT", Some("EST5EDT")),
        ("GMT", Some("GMT")),
        // Chrome says `Etc/Unknown` and formats as UTC.
        ("", Some("UTC")),
        ("/usr/share/zoneinfo/Europe/Paris", Some("Europe/Paris")),
        (":/usr/share/zoneinfo/posix/Asia/Tokyo", Some("Asia/Tokyo")),
        ("Nonsense/Zone", None),
        // A rule without a name, which Chrome guesses one for.
        ("CET-1CEST", None),
    ];

    #[test]
    fn tz_names_the_zone_chromium_names() {
        let localtime = || Some("/usr/share/zoneinfo/Europe/Oslo".into());
        let zone = |variable: Option<&str>| {
            unix_time_zone(variable, localtime, |name| {
                !["Nonsense/Zone", "CET-1CEST"].contains(&name)
            })
        };
        assert_eq!(zone(None).as_deref(), Some("Europe/Oslo"));
        // macOS keeps its zones in a folder of their version.
        let on_macos = || Some("/private/var/db/timezone/tz/2026a.1.0/zoneinfo/Europe/Oslo".into());
        assert_eq!(
            unix_time_zone(None, on_macos, |_| true).as_deref(),
            Some("Europe/Oslo")
        );
        let zones = ORACLE.split_once("\"zones\"").unwrap().1;
        let mut strings = zones.split('"').skip(1).step_by(2);
        let mut compared = 0;
        while let (Some(variable), Some(chromium)) = (strings.next(), strings.next()) {
            compared += 1;
            let div = zone(Some(variable));
            match KNOWN_DIFFERENCES.iter().find(|(tz, _)| *tz == variable) {
                Some((_, listed)) => {
                    assert_eq!(div.as_deref(), *listed, "TZ={variable}");
                    assert_ne!(div.as_deref(), Some(chromium), "TZ={variable} is settled");
                }
                None => assert_eq!(div.as_deref(), Some(chromium), "TZ={variable}"),
            }
        }
        assert_eq!(compared, 15);
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use windows_sys::core::{s, w, PCWSTR};
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::Globalization::GetUserDefaultGeoName;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };
    use windows_sys::Win32::System::Time::{
        GetDynamicTimeZoneInformation, DYNAMIC_TIME_ZONE_INFORMATION, TIME_ZONE_ID_INVALID,
    };

    pub(super) fn time_zone() -> Option<String> {
        let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
        // SAFETY: the call fills the structure it is given.
        if unsafe { GetDynamicTimeZoneInformation(&mut zone) } == TIME_ZONE_ID_INVALID {
            return None;
        }
        let end = zone.TimeZoneKeyName.iter().position(|&unit| unit == 0)?;
        iana_name(&zone.TimeZoneKeyName[..end], region().as_deref())
    }

    /// The user's region, an ISO 3166 code such as `SE`: one Windows zone
    /// covers several countries, each with a city of its own.
    fn region() -> Option<Vec<u8>> {
        let mut name = [0_u16; 16];
        // SAFETY: the length is the buffer's.
        let length = unsafe { GetUserDefaultGeoName(name.as_mut_ptr(), name.len() as i32) };
        // The length counts the terminator. A continent has a number instead.
        let code = name.get(..usize::try_from(length).ok()?.checked_sub(1)?)?;
        (code.len() == 2)
            .then(|| code.iter().map(|&unit| u8::try_from(unit).ok()).collect())
            .flatten()
    }

    /// `ucal_getTimeZoneIDForWindowsID` of the ICU in Windows 10 1903 and
    /// later. It is looked up at run time, so an older system has no zone
    /// name rather than a program that does not start.
    pub(super) fn iana_name(windows_name: &[u16], region: Option<&[u8]>) -> Option<String> {
        type TimeZoneIdForWindowsId = unsafe extern "C" fn(
            *const u16,
            i32,
            *const core::ffi::c_char,
            *mut u16,
            i32,
            *mut i32,
        ) -> i32;
        let library: PCWSTR = w!("icu.dll");
        let region = region.map(|region| {
            let mut text = region.to_vec();
            text.push(0);
            text
        });
        // SAFETY: the library comes from the system folder. The function has
        // the documented C signature, every pointer is valid for the length
        // passed, and the library stays loaded until after the call.
        unsafe {
            let icu = LoadLibraryExW(library, std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if icu.is_null() {
                return None;
            }
            let name = GetProcAddress(icu, s!("ucal_getTimeZoneIDForWindowsID")).and_then(|call| {
                let call: TimeZoneIdForWindowsId = std::mem::transmute(call);
                let mut out = [0_u16; 128];
                let mut status = 0_i32;
                let length = call(
                    windows_name.as_ptr(),
                    windows_name.len() as i32,
                    region
                        .as_ref()
                        .map_or(std::ptr::null(), |text| text.as_ptr().cast()),
                    out.as_mut_ptr(),
                    out.len() as i32,
                    &mut status,
                );
                // Positive codes are errors, negative ones warnings.
                let length = usize::try_from(length).ok().filter(|&length| length > 0)?;
                (status <= 0)
                    .then(|| out.get(..length).map(String::from_utf16_lossy))
                    .flatten()
            });
            FreeLibrary(icu);
            name
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn named(name: &str, region: Option<&str>) -> Option<String> {
            let units: Vec<u16> = name.encode_utf16().collect();
            iana_name(&units, region.map(str::as_bytes))
        }

        /// CLDR's `windowsZones`: a zone's default (territory 001), and its
        /// name in a country.
        #[test]
        fn windows_names_become_iana_names() {
            let berlin = "W. Europe Standard Time";
            assert_eq!(named(berlin, None).as_deref(), Some("Europe/Berlin"));
            assert_eq!(
                named(berlin, Some("SE")).as_deref(),
                Some("Europe/Stockholm")
            );
            assert_eq!(named(berlin, Some("JP")).as_deref(), Some("Europe/Berlin"));
            assert_eq!(
                named("Pacific Standard Time", Some("US")).as_deref(),
                Some("America/Los_Angeles")
            );
            assert_eq!(named("No Such Time", None), None);
        }

        #[test]
        fn this_computer_has_a_zone() {
            let zone = time_zone().unwrap();
            assert!(zone == "UTC" || zone.contains('/'), "{zone}");
        }
    }
}
