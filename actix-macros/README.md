# actix-macros

> Attribute macros for async entry points and tests in Actix.

<!-- prettier-ignore-start -->

[![crates.io](https://img.shields.io/crates/v/actix-macros?label=latest)](https://crates.io/crates/actix-macros)
[![Documentation](https://docs.rs/actix-macros/badge.svg?version=0.2.5)](https://docs.rs/actix-macros/0.2.5)
![Version](https://img.shields.io/badge/rustc-1.89+-ab6000.svg)
![MIT or Apache 2.0 licensed](https://img.shields.io/crates/l/actix-macros.svg)
<br />
[![Dependency Status](https://deps.rs/crate/actix-macros/0.2.5/status.svg)](https://deps.rs/crate/actix-macros/0.2.5)
![Download](https://img.shields.io/crates/d/actix-macros.svg)
[![Chat on Discord](https://img.shields.io/discord/771444961383153695?label=chat&logo=discord)](https://discord.gg/NWpN5mmg3x)

<!-- prettier-ignore-end -->

The [`actix-rt`](https://docs.rs/actix-rt) crate re-exports both macros through its default `macros` feature.

- Use `#[actix_rt::main]` to run an async `main` function in an Actix system.
- Use `#[actix_rt::test]` to run each async test in its own Actix system.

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
