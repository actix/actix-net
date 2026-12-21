//! Shared `/etc/resolv.conf` reader for Linux and BSD systems.
//!
//! Each call reads the file and selects the first usable `nameserver` address in file order.
//! Loopback addresses are kept so queries can use the configured local resolver.
//!
//! The parser accepts IPv4 and IPv6 addresses, whitespace, and `#` or `;` comments. It skips malformed
//! entries and addresses rejected by [`crate::usable_address`]. Scoped IPv6 addresses are skipped
//! because [`IpAddr`] cannot represent their interface scope.
//!
//! File read errors are returned unchanged. If no usable address is listed, the reader returns
//! [`io::ErrorKind::NotFound`], including when the file has no `nameserver` entries.

use std::{fs, io, net::IpAddr, str};

pub(super) fn system_dns_resolver() -> io::Result<IpAddr> {
    let config = fs::read("/etc/resolv.conf")?;

    parse_resolv_conf(&config).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "No usable nameserver in /etc/resolv.conf",
        )
    })
}

fn parse_resolv_conf(config: &[u8]) -> Option<IpAddr> {
    config.split(|&byte| byte == b'\n').find_map(|line| {
        // Returns line before any trailing comments, or whole line.
        let directive = line.split(|&byte| matches!(byte, b'#' | b';')).next()?;

        let mut fields = str::from_utf8(directive).ok()?.split_whitespace();

        if fields.next()? != "nameserver" {
            return None;
        }

        fields
            .next()?
            .parse()
            .ok()
            .filter(|&ip| crate::usable_address(ip))
    })
}

#[cfg(test)]
mod tests {
    use indoc::indoc;

    use super::*;

    #[test]
    fn preserves_nameserver_order_and_local_stub() {
        let config = indoc! {b"
            search example.test
            nameserver 127.0.0.53
            nameserver 192.0.2.53
        "};

        assert_eq!(
            parse_resolv_conf(config),
            Some("127.0.0.53".parse().unwrap())
        );
    }

    #[test]
    fn accepts_ipv6_whitespace_and_comments() {
        let config = indoc! {b"
            # nameserver 192.0.2.1\r
            ; nameserver 192.0.2.2
            \t nameserver\t2001:db8::53# comment
             nameserver 192.0.2.53 ; comment
        "};

        assert_eq!(
            parse_resolv_conf(config),
            Some("2001:db8::53".parse().unwrap())
        );
    }

    #[test]
    fn ignores_non_utf8_comments() {
        let config = b"# caf\xe9\nnameserver 192.0.2.53 ; caf\xe9\n";

        assert_eq!(
            parse_resolv_conf(config),
            Some("192.0.2.53".parse().unwrap())
        );
    }

    #[test]
    fn skips_malformed_entries_and_unusable_addresses() {
        let config = indoc! {b"
            nameserver
            nameserver invalid
            nameservers 192.0.2.1
            nameserver 0.0.0.0
            nameserver ::
            nameserver 224.0.0.53
            nameserver ff02::1
            nameserver 255.255.255.255
            nameserver ::ffff:0.0.0.0
            nameserver ::ffff:255.255.255.255
            nameserver ::ffff:224.0.0.53
            nameserver fe80::53%eth0
            nameserver fe80::53
            nameserver 192.0.2.53; comment
        "};

        assert_eq!(
            parse_resolv_conf(config),
            Some("192.0.2.53".parse().unwrap())
        );
    }

    #[test]
    fn returns_none_without_a_usable_nameserver() {
        for config in [
            "",
            "# nameserver 192.0.2.1",
            "search example.test",
            "nameserver invalid",
        ] {
            assert_eq!(parse_resolv_conf(config.as_bytes()), None);
        }
    }
}
