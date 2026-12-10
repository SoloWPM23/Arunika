//! Validasi dan normalisasi URL runtime; hanya alamat lokal dan jaringan privat yang diterima.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

/// Alasan URL runtime ditolak.
#[derive(Debug, PartialEq, thiserror::Error)]
pub enum runtimeUrlError {
    #[error("the runtime URL is not valid")]
    invalid,
    #[error("only http and https are supported")]
    unsupportedScheme,
    #[error("the runtime must run on this computer or the local network")]
    hostNotAllowed,
}

/// Memeriksa apakah IP adalah localhost atau jaringan privat.
fn allowedIp(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4 == Ipv4Addr::LOCALHOST || v4.is_private(),
        IpAddr::V6(v6) => v6 == Ipv6Addr::LOCALHOST,
    }
}

/// Menormalisasi URL runtime menjadi skema, host, dan port, lalu menolak host yang tidak diizinkan.
pub fn normalizeRuntimeUrl(input: &str) -> Result<String, runtimeUrlError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(runtimeUrlError::invalid);
    }
    let withScheme = if trimmed.contains("://") { trimmed.to_string() } else { format!("http://{trimmed}") };
    let url = Url::parse(&withScheme).map_err(|_| runtimeUrlError::invalid)?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(runtimeUrlError::unsupportedScheme);
    }
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        return Err(runtimeUrlError::invalid);
    }
    if !matches!(url.path().trim_end_matches('/'), "" | "/v1" | "/api/v1") {
        return Err(runtimeUrlError::invalid);
    }
    let allowed = match url.host() {
        Some(Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(v4)) => allowedIp(IpAddr::V4(v4)),
        Some(Host::Ipv6(v6)) => allowedIp(IpAddr::V6(v6)),
        None => false,
    };
    if !allowed {
        return Err(runtimeUrlError::hostNotAllowed);
    }
    let host = url.host_str().ok_or(runtimeUrlError::invalid)?;
    Ok(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Alamat lokal dan privat diterima.
    #[test]
    fn acceptsLocalAndPrivateAddresses() {
        let cases = [
            ("http://localhost:1234", "http://localhost:1234"),
            ("localhost:505", "http://localhost:505"),
            ("http://127.0.0.1:505/", "http://127.0.0.1:505"),
            ("http://[::1]:1234", "http://[::1]:1234"),
            ("http://10.1.2.3:1234", "http://10.1.2.3:1234"),
            ("http://172.16.0.5:1234", "http://172.16.0.5:1234"),
            ("http://172.31.255.255:1234", "http://172.31.255.255:1234"),
            ("http://192.168.1.20:1234/v1", "http://192.168.1.20:1234"),
            ("http://LOCALHOST:1234/api/v1/", "http://localhost:1234"),
            ("https://192.168.1.20/v1", "https://192.168.1.20"),
        ];
        for (input, expected) in cases {
            assert_eq!(normalizeRuntimeUrl(input).as_deref(), Ok(expected), "{input}");
        }
    }

    /// Host publik dan nama domain ditolak.
    #[test]
    fn rejectsPublicAndNamedHosts() {
        for input in [
            "http://8.8.8.8:1234",
            "http://172.32.0.1:1234",
            "http://192.169.0.1:1234",
            "http://127.0.0.2:1234",
            "http://[2001:db8::1]:1234",
            "http://example.com:1234",
            "http://localhost.example.com",
            "http://0.0.0.0:1234",
        ] {
            assert_eq!(normalizeRuntimeUrl(input), Err(runtimeUrlError::hostNotAllowed), "{input}");
        }
    }

    /// Input yang rusak ditolak.
    #[test]
    fn rejectsMalformedInput() {
        assert_eq!(normalizeRuntimeUrl(""), Err(runtimeUrlError::invalid));
        assert_eq!(normalizeRuntimeUrl("ftp://localhost:21"), Err(runtimeUrlError::unsupportedScheme));
        assert_eq!(normalizeRuntimeUrl("http://user:pass@localhost:1234"), Err(runtimeUrlError::invalid));
        assert_eq!(normalizeRuntimeUrl("http://localhost:1234/v1/models"), Err(runtimeUrlError::invalid));
        assert_eq!(normalizeRuntimeUrl("http://localhost:1234?x=1"), Err(runtimeUrlError::invalid));
        assert_eq!(normalizeRuntimeUrl("http://localhost:99999"), Err(runtimeUrlError::invalid));
    }
}
