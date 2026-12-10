use super::{WebAddress, is_local_server};

/// The server a development build talks to.
const DEV: Option<&str> = Some("http://127.0.0.1:7400");

/// Opens for a build talking to a development server (the most it allows).
fn ok(text: &str) -> bool {
    WebAddress::parse(text, DEV).is_some()
}

#[test]
fn https_opens_anywhere() {
    assert!(ok("https://github.com/bitbound/kizuna/releases/tag/v0.4.0"));
    assert!(ok(
        "https://idm-dev.bitbound.app/oauth/v2/authorize?client_id=1&state=a-b_c"
    ));
    assert!(ok("HTTPS://Chat.Example.org:8443/x#y"), "any case");
    assert!(ok("https://[2001:db8::1]/"));
    assert!(ok("https://10.0.0.5"));
}

#[test]
fn http_opens_only_to_this_computer_in_a_development_build() {
    assert!(is_local_server(DEV));
    assert!(is_local_server(Some("http://localhost:7400")));
    assert!(is_local_server(Some("https://[::1]")));
    for released in [None, Some("https://kizuna-dev.bitbound.app"), Some("")] {
        assert!(!is_local_server(released), "{released:?}");
        for local in [
            "http://127.0.0.1:8080/authorize",
            "http://localhost:3000",
            "http://[::1]",
        ] {
            assert_eq!(
                WebAddress::parse(local, released),
                None,
                "{local} for {released:?}"
            );
        }
        assert!(
            WebAddress::parse("https://localhost:8443", released).is_some(),
            "https is"
        );
        assert!(WebAddress::parse("https://github.com/r", released).is_some());
    }
}

#[test]
fn http_opens_only_to_this_computer() {
    assert!(ok("http://127.0.0.1:8080/authorize"));
    assert!(ok("http://127.1.2.3"));
    assert!(ok("http://[::1]:7000/x"));
    assert!(ok("http://localhost:3000"));
    assert!(ok("HTTP://LocalHost"));
    for elsewhere in [
        "http://chat.example.org",
        "http://192.168.1.10",
        "http://[2001:db8::1]",
        "http://localhost.example.org",
        "http://127.0.0.1.example.org",
    ] {
        assert!(!ok(elsewhere), "{elsewhere}");
    }
}

#[test]
fn other_schemes_and_paths_are_refused() {
    for bad in [
        "",
        "file:///etc/passwd",
        "file://host/share/x.exe",
        "smb://host/share/x.exe",
        "search-ms:query=x&crumb=location:\\\\host\\share",
        "\\\\host\\share\\x.exe",
        "//host/share",
        "javascript:alert(1)",
        "ms-settings:",
        "ftp://chat.example.org",
        "chat.example.org",
        "https:chat.example.org",
    ] {
        assert!(!ok(bad), "{bad:?}");
    }
}

#[test]
fn malformed_addresses_are_refused() {
    for bad in [
        "https://",
        "https://:443",
        "https://good.example@evil.example",
        "https://user:pass@chat.example.org",
        "https://chat.example.org:0",
        "https://chat.example.org:99999",
        "https://chat.example.org:",
        "https://chat.example.org:8x",
        "https://::1/",
        "https://[::1",
        "https://[not-v6]/",
        "https://[::1]x",
        "https://chat..example.org",
        "https://-chat.example.org",
        "https://chat_example.org",
        "https://999.1.1.1",
        "https://1.2.3",
        "https://chat.example.org/a b",
        "https://chat.example.org\\@evil.example",
        "https://chät.example.org",
        "https://chat.example.org/\n",
    ] {
        assert!(!ok(bad), "{bad:?}");
    }
}

#[test]
fn an_address_reads_back_in_lower_case() {
    let address = WebAddress::parse("HTTPS://Chat.Example.ORG:8443/Path?Q=1", None).unwrap();
    assert_eq!(address.host(), "chat.example.org");
    assert_eq!(address.rest(), "/Path?Q=1");
    assert_eq!(
        address.to_string(),
        "https://chat.example.org:8443/Path?Q=1"
    );
    let v6 = WebAddress::parse("http://[::1]:7000", DEV).unwrap();
    assert_eq!(v6.host(), "[::1]");
    assert!(v6.is_local());
    assert_eq!(v6.to_string(), "http://[::1]:7000");
}
