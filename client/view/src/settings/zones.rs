//! The time zones Settings → Profile offers (the sample's "Time zone" menu, with IANA names,
//! as the contract keeps them): not set, this device's, the one the profile has, and the
//! common ones, by their offset from UTC now, then by name. Each reads "Tokyo (UTC+9)": the
//! offset from the host (it knows the time zone database), at the time given.

use kizuna_client_core::backend::profiles::timezone_ok;

use super::words;

/// The common zones, one or more for every offset people live at.
pub const COMMON: [&str; 54] = [
    "Pacific/Honolulu",
    "America/Anchorage",
    "America/Los_Angeles",
    "America/Phoenix",
    "America/Denver",
    "America/Chicago",
    "America/Mexico_City",
    "America/New_York",
    "America/Toronto",
    "America/Bogota",
    "America/Halifax",
    "America/Santiago",
    "America/Sao_Paulo",
    "America/Argentina/Buenos_Aires",
    "Atlantic/Azores",
    "UTC",
    "Europe/London",
    "Europe/Dublin",
    "Europe/Lisbon",
    "Africa/Lagos",
    "Europe/Paris",
    "Europe/Berlin",
    "Europe/Madrid",
    "Europe/Rome",
    "Europe/Amsterdam",
    "Europe/Stockholm",
    "Europe/Warsaw",
    "Africa/Cairo",
    "Africa/Johannesburg",
    "Europe/Athens",
    "Europe/Helsinki",
    "Europe/Istanbul",
    "Europe/Moscow",
    "Africa/Nairobi",
    "Asia/Dubai",
    "Asia/Tehran",
    "Asia/Karachi",
    "Asia/Kolkata",
    "Asia/Kathmandu",
    "Asia/Dhaka",
    "Asia/Bangkok",
    "Asia/Jakarta",
    "Asia/Singapore",
    "Asia/Shanghai",
    "Asia/Hong_Kong",
    "Asia/Taipei",
    "Asia/Manila",
    "Asia/Seoul",
    "Asia/Tokyo",
    "Australia/Perth",
    "Australia/Adelaide",
    "Australia/Brisbane",
    "Australia/Sydney",
    "Pacific/Auckland",
];

/// One choice: the IANA name kept (empty: not set) and how the menu says it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ZoneOption {
    pub name: String,
    pub label: String,
}

/// The place a zone is named for: "Buenos Aires" for `America/Argentina/Buenos_Aires`.
#[must_use]
pub fn city(name: &str) -> String {
    name.rsplit('/').next().unwrap_or(name).replace('_', " ")
}

/// An offset in seconds east of UTC as the menu writes it: "UTC+9", "UTC+5:30", "UTC−3",
/// "UTC+0".
#[must_use]
pub fn offset_label(seconds: i32) -> String {
    let sign = if seconds < 0 { '\u{2212}' } else { '+' };
    let minutes = seconds.unsigned_abs() / 60;
    match minutes % 60 {
        0 => format!("UTC{sign}{}", minutes / 60),
        m => format!("UTC{sign}{}:{m:02}", minutes / 60),
    }
}

/// `name` as the menu says it: its place and its offset now, if `offset` knows it.
fn label(name: &str, offset: Option<i32>) -> String {
    let place = city(name);
    match offset {
        Some(seconds) if name != "UTC" => format!("{place} ({})", offset_label(seconds)),
        _ => place,
    }
}

/// The menu: "Not set" first, then `device` (this device's zone, said so), then every other
/// zone (`current`, the profile's, if it isn't a common one) by offset and name. `offset`
/// reads a zone's offset now (seconds east), `None` where the host doesn't know it. A device
/// or current zone the contract wouldn't take (`timezone_ok`) isn't offered.
#[must_use]
pub fn options(
    current: &str,
    device: &str,
    offset: impl Fn(&str) -> Option<i32>,
) -> Vec<ZoneOption> {
    let ok = |n: &&str| timezone_ok(n);
    let current = Some(current).filter(ok).unwrap_or("");
    let device = Some(device).filter(ok).unwrap_or("");
    let mut rest: Vec<(i32, String, String)> = COMMON
        .iter()
        .copied()
        .chain([current])
        .filter(|n| !n.is_empty() && *n != device)
        .map(|n| {
            let at = offset(n);
            (at.unwrap_or(0), label(n, at), n.to_owned())
        })
        .collect();
    rest.sort();
    rest.dedup_by(|a, b| a.2 == b.2);
    let mut all = vec![ZoneOption {
        name: String::new(),
        label: words::ZONE_NOT_SET.to_owned(),
    }];
    if !device.is_empty() {
        all.push(ZoneOption {
            name: device.to_owned(),
            label: words::this_device_zone(&label(device, offset(device))),
        });
    }
    all.extend(
        rest.into_iter()
            .map(|(_, label, name)| ZoneOption { name, label }),
    );
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offset(name: &str) -> Option<i32> {
        match name {
            "Asia/Tokyo" => Some(9 * 3600),
            "Asia/Kolkata" => Some(5 * 3600 + 1800),
            "America/Sao_Paulo" => Some(-3 * 3600),
            "Europe/London" | "UTC" => Some(0),
            _ => None,
        }
    }

    #[test]
    fn zones_read_as_their_place_and_offset() {
        assert_eq!(city("America/Argentina/Buenos_Aires"), "Buenos Aires");
        assert_eq!(offset_label(9 * 3600), "UTC+9");
        assert_eq!(offset_label(5 * 3600 + 1800), "UTC+5:30");
        assert_eq!(offset_label(-3 * 3600), "UTC\u{2212}3");
        assert_eq!(offset_label(0), "UTC+0");
        assert_eq!(label("Asia/Tokyo", offset("Asia/Tokyo")), "Tokyo (UTC+9)");
        assert_eq!(label("UTC", Some(0)), "UTC");
        assert_eq!(label("Mars/Base", None), "Base");
    }

    #[test]
    fn not_set_then_this_device_then_by_offset() {
        let all = options("Mars/Base", "Asia/Tokyo", offset);
        assert_eq!(all[0].name, "");
        assert_eq!(all[0].label, words::ZONE_NOT_SET);
        assert_eq!(all[1].name, "Asia/Tokyo");
        assert_eq!(all[1].label, words::this_device_zone("Tokyo (UTC+9)"));
        assert_eq!(
            all.iter().filter(|z| z.name == "Asia/Tokyo").count(),
            1,
            "once"
        );
        assert!(
            all.iter().any(|z| z.name == "Mars/Base"),
            "the profile's own"
        );
        let at = |n: &str| all.iter().position(|z| z.name == n).unwrap();
        assert!(at("America/Sao_Paulo") < at("Europe/London"));
        assert!(at("Europe/London") < at("Asia/Kolkata"));
        assert_eq!(
            all.len(),
            COMMON.len() + 2,
            "not set, the profile's; Tokyo moved up"
        );

        // Names the contract wouldn't take aren't offered.
        let odd = options("not a zone", "../etc", offset);
        assert!(
            odd.iter()
                .all(|z| z.name != "not a zone" && z.name != "../etc")
        );
        assert!(!odd[1].label.ends_with("this device"));
    }
}
