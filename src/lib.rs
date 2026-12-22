#![deny(missing_docs)]
#![doc = include_str!("../README.md")]
#![cfg_attr(test, deny(warnings))]

use std::net::TcpListener;

/// Easily add a `--port` flag to clap.
///
/// ## Usage
/// ```rust
/// #[derive(Debug, clap::Parser)]
/// struct Cli {
///   #[clap(flatten)]
///   port: clap_port_flag::Port,
/// }
/// #
/// # fn main() {}
/// ```
#[derive(clap::Args, Debug)]
pub struct Port {
    /// The network address and port to listen to.
    #[cfg(feature = "addr_with_port")]
    #[clap(short = 'a', long = "address", default_value = "127.0.0.1:80")]
    address: std::net::SocketAddr,

    /// The network address to listen to.
    #[cfg(not(feature = "addr_with_port"))]
    #[clap(short = 'a', long = "address", default_value = "127.0.0.1")]
    address: String,

    /// The network port to listen to.
    #[cfg(not(feature = "addr_with_port"))]
    #[clap(short = 'p', long = "port", env = "PORT", group = "bind")]
    port: Option<u16>,

    /// A previously opened network socket.
    #[cfg(feature = "fd")]
    #[cfg_attr(unix, clap(long = "listen-fd", env = "LISTEN_FDS", group = "bind"))]
    #[cfg_attr(
        windows,
        clap(long = "listen-fd", env = "SYSTEMFD_SOCKET_SERVER", group = "bind")
    )]
    #[cfg_attr(not(any(unix, windows)), clap(long = "listen-fd", group = "bind"))]
    fd: Option<String>,
}

/// Create a TCP socket.
impl Port {
    /// Create a TCP socket from the passed in port or file descriptor.
    pub fn bind(&self) -> std::io::Result<TcpListener> {
        #[cfg(feature = "fd")]
        if self.fd.is_some() {
            let mut listenfd = listenfd::ListenFd::from_env();
            if let Some(listener) = listenfd.take_tcp_listener(0)? {
                return Ok(listener);
            }
        }

        #[cfg(feature = "addr_with_port")]
        {
            let addr: std::net::SocketAddr = self.address;
            TcpListener::bind(addr)
        }
        #[cfg(not(feature = "addr_with_port"))]
        {
            let addr: &str = self.address.as_str();
            if let Some(port) = self.port {
                TcpListener::bind((addr, port))
            } else {
                Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "No port supplied.",
                ))
            }
        }
    }

    /// Create a TCP socket by calling to `.bind()`. If it fails, create a socket
    /// on `port`.
    ///
    /// Useful to create a default socket to listen to if none was passed.
    #[cfg(feature = "addr_with_port")]
    pub fn bind_or(&self, port: u16) -> std::io::Result<TcpListener> {
        let mut addr = self.address;
        addr.set_port(port);

        self.bind().or_else(|_| TcpListener::bind(addr))
    }

    /// Create a TCP socket by calling to `.bind()`. If it fails, create a socket
    /// on `port`.
    ///
    /// Useful to create a default socket to listen to if none was passed.
    #[cfg(not(feature = "addr_with_port"))]
    pub fn bind_or(&self, port: u16) -> std::io::Result<TcpListener> {
        self.bind()
            .or_else(|_| TcpListener::bind((self.address.as_str(), port)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use clap::Parser;

    #[derive(Debug, Parser)]
    struct Cli {
        #[clap(flatten)]
        port: Port,
    }

    #[cfg(not(feature = "addr_with_port"))]
    #[test]
    fn test_cli() {
        let args = Cli::try_parse_from(["test", "--address", "1.2.3.4", "--port", "1234"]);
        assert!(args.is_ok(), "Not ok: {:?}", args.unwrap_err());
        let args = args.unwrap();
        assert_eq!(args.port.address, "1.2.3.4");
        assert_eq!(args.port.port, Some(1234));
    }

    #[cfg(feature = "addr_with_port")]
    #[test]
    fn test_cli() {
        let args = Cli::try_parse_from(["test", "--address", "1.2.3.4:8080"]);
        assert!(args.is_ok(), "Not ok: {:?}", args.unwrap_err());
        let args = args.unwrap();
        let exp = std::net::SocketAddr::V4(std::net::SocketAddrV4::new(
            std::net::Ipv4Addr::new(1, 2, 3, 4),
            8080,
        ));
        assert_eq!(args.port.address, exp);
    }

    #[cfg(feature = "fd")]
    #[test]
    fn test_listen_fd_env_name() {
        use clap::CommandFactory;

        let cmd = Cli::command();
        let arg = cmd
            .get_arguments()
            .find(|a| a.get_id() == "fd")
            .expect("fd argument should exist when `fd` feature is enabled");

        #[cfg(unix)]
        assert_eq!(arg.get_env().and_then(|s| s.to_str()), Some("LISTEN_FDS"));

        #[cfg(windows)]
        assert_eq!(
            arg.get_env().and_then(|s| s.to_str()),
            Some("SYSTEMFD_SOCKET_SERVER")
        );
    }

    #[cfg(feature = "fd")]
    #[test]
    fn test_listen_fd_cli() {
        let args = Cli::try_parse_from(["test", "--listen-fd", "1"]);
        assert!(args.is_ok(), "Not ok: {:?}", args.unwrap_err());
        let args = args.unwrap();
        assert_eq!(args.port.fd.as_deref(), Some("1"));
    }

    #[cfg(all(feature = "fd", not(feature = "addr_with_port")))]
    #[test]
    fn test_port_and_listen_fd_conflict() {
        let args = Cli::try_parse_from(["test", "--port", "1234", "--listen-fd", "1"]);
        assert!(args.is_err());
    }

    #[cfg(not(feature = "addr_with_port"))]
    #[test]
    fn test_bind_and_bind_or() {
        let args = Cli::try_parse_from(["test", "--port", "0"]).unwrap();
        let listener = args.port.bind().expect("should bind ephemeral port");
        assert!(listener.local_addr().unwrap().port() > 0);

        let args = Cli::try_parse_from(["test"]).unwrap();
        assert!(args.port.bind().is_err());
        let listener = args.port.bind_or(0).expect("should fall back to port 0");
        assert!(listener.local_addr().unwrap().port() > 0);
    }

    #[cfg(all(feature = "fd", not(feature = "addr_with_port")))]
    #[test]
    fn test_bind_listen_fd_without_env() {
        let args = Cli::try_parse_from(["test", "--listen-fd", "1"]).unwrap();
        assert!(args.port.bind().is_err());
        let listener = args
            .port
            .bind_or(0)
            .expect("should fall back to port 0 when no listenfd socket is present");
        assert!(listener.local_addr().unwrap().port() > 0);
    }
}
