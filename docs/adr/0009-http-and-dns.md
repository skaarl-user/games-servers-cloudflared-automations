# 0009: HTTP and private DNS

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

- All requests of our software use Quad9 DNS over HTTPS by default. The user can disable it.
- The software must not change to a different resolver silently.
- Quad9 stopped DNS over HTTPS with HTTP/1.1 on 2025-12-15. A client must use HTTP/2 [1].

## Options

| Option | Advantages | Disadvantages |
|---|---|---|
| `ureq` | Small, without `unsafe` code | HTTP/1.1 only, so it cannot use Quad9 |
| `reqwest` with the full `hickory-resolver` | Ready to use | 110 crates on Windows. It has more functions than we need. |
| `reqwest` with a small resolver of our own, and `hickory-proto` for the DNS messages | 91 crates. The behavior is easy to examine. | We write approximately 100 lines |

## Decision

Use `reqwest` with `rustls` and HTTP/2. Supply a small resolver that sends each query to Quad9.

- One HTTP client in `gsm-net` makes all requests. Clippy forbids the direct use of `reqwest` in other crates.
- The resolver connects to `9.9.9.9` or `149.112.112.112`. It verifies the certificate for `dns.quad9.net`.
- If the two addresses do not answer, the request fails. The software tells the user and shows the setting.
- If the user disables Quad9, the software uses the resolver of the operating system.
- If Quad9 blocks a name, the software says that the name was blocked or does not exist.
- Permit only HTTPS, also after a redirect. Set a time limit and a size limit for each request.
- Do not use the proxy settings of the operating system. A proxy could resolve the names itself.
- Do not send telemetry. The software sends no data about the user.

### Details

The thread that built `gsm-net` added these rules:

- The resolver asks only for IPv4 addresses, because the software connects to Quad9 through IPv4.
- Each query uses a new connection, so that an old connection cannot cause a false alert about Quad9.
- If the first address gives no correct answer in 12 seconds, the resolver asks the second address.
- An address must contain a host name. An IP address would not use the resolver.
- Do not connect to a private or local address. Thus, a hostile name cannot reach a device in the local network.
- Follow a maximum of five redirects. Each redirect must obey the same rules.
- An error message contains only the host name, because a redirect address of GitHub contains temporary access data.
- A download goes to a temporary file first. After the check of the checksum, the software moves it to its destination.

| Limit | Value |
|---|---|
| Time to find the address and to connect | 45 seconds |
| Time without new data | 1 minute |
| Total time of a request for a small file | 2 minutes |
| Total time of a download | 2 hours |
| Size | The caller must give a limit for each request |

### Hosts

| Host | Purpose |
|---|---|
| `raw.githubusercontent.com` | Signed metadata |
| `github.com` and its download hosts | Release files, and `cloudflared` |
| `piston-meta.mojang.com` | The version list of Minecraft |
| `piston-data.mojang.com`, and `launcher.mojang.com` for old versions | Minecraft server |
| `api.adoptium.net` and its download hosts | Java |
| `api.github.com` | The version and the checksum of `cloudflared` |
| `pkgs.tailscale.com` | Tailscale, only if the user selected this add-on |
| `download.microsoft.com` | The XNA Framework |

## Effects

- Our test showed that all names go through our resolver, also `localhost`. A stopped resolver stops the request.
- The real Quad9 service answered our messages with HTTP/2 and refused HTTP/1.1.
- Quad9 can see the names of the hosts, but not the contents.
- The operating system supplies the root certificates. A program that adds its own root certificate, such as some antivirus software, can read our requests.
- On Windows, the operating system also examines if a certificate is revoked. For this, it can send its own requests with its own DNS settings.
- This rule does not apply to other programs. The game servers, `cloudflared`, Tailscale, `winget`, and `pacman` use their own DNS settings.
- A computer that needs a proxy for internet access cannot use the software in the first release.

## Sources

1. [End of HTTP/1.1, Quad9](https://quad9.net/news/blog/doh-http-1-1-retirement/)
