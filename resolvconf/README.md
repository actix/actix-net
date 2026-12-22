# resolvconf

<!-- prettier-ignore-start -->

[![crates.io](https://img.shields.io/crates/v/resolvconf?label=latest)](https://crates.io/crates/resolvconf)
[![Documentation](https://docs.rs/resolvconf/badge.svg?version=0.1.3)](https://docs.rs/resolvconf/0.1.3)
![Version](https://img.shields.io/badge/rustc-1.89+-ab6000.svg)
![MIT or Apache 2.0 licensed](https://img.shields.io/crates/l/resolvconf.svg)
<br />
[![Dependency Status](https://deps.rs/crate/resolvconf/0.1.3/status.svg)](https://deps.rs/crate/resolvconf/0.1.3)
![Download](https://img.shields.io/crates/d/resolvconf.svg)
[![Chat on Discord](https://img.shields.io/discord/771444961383153695?label=chat&logo=discord)](https://discord.gg/NWpN5mmg3x)

<!-- prettier-ignore-end -->

<!-- cargo-rdme start -->

Read the system's configured DNS resolver address.

The [`system_dns_resolver`](https://docs.rs/resolvconf/latest/resolvconf/fn.system_dns_resolver.html) function is available on Linux, BSD systems, macOS, and Windows.

## Examples

```rust
let resolver = resolvconf::system_dns_resolver()?;
println!("DNS resolver = {resolver}"); // E.g.: DNS resolver = 10.0.1.53
```

<!-- cargo-rdme end -->

## Sponsors

<a href="https://www.blacksmith.sh/">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/blacksmith-logo-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/blacksmith-logo-light.svg" />
    <img alt="CI powered by Blacksmith" src="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/blacksmith-logo-light.svg" width="280" />
  </picture>
</a>
<a href="https://codspeed.io/?utm_source=oss-sponsorship&utm_medium=actix">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/codspeed-logo-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/codspeed-logo-light.svg" />
    <img alt="CodSpeed logo" src="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/codspeed-logo-light.svg" width="280" />
  </picture>
</a>
