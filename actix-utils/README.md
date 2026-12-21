# actix-utils

> Utilities for tracking tasks and working with futures in Actix.

<!-- prettier-ignore-start -->

[![crates.io](https://img.shields.io/crates/v/actix-utils?label=latest)](https://crates.io/crates/actix-utils)
[![Documentation](https://docs.rs/actix-utils/badge.svg?version=3.0.2)](https://docs.rs/actix-utils/3.0.2)
![Version](https://img.shields.io/badge/rustc-1.89+-ab6000.svg)
![MIT or Apache 2.0 licensed](https://img.shields.io/crates/l/actix-utils.svg)
<br />
[![Dependency Status](https://deps.rs/crate/actix-utils/3.0.2/status.svg)](https://deps.rs/crate/actix-utils/3.0.2)
![Download](https://img.shields.io/crates/d/actix-utils.svg)
[![Chat on Discord](https://img.shields.io/discord/771444961383153695?label=chat&logo=discord)](https://discord.gg/NWpN5mmg3x)

<!-- prettier-ignore-end -->

- [`Counter`](https://docs.rs/actix-utils/latest/actix_utils/counter/struct.Counter.html) tracks active guards and can wake a waiting task when the count drops below capacity.
- [`Either`](https://docs.rs/actix-utils/latest/actix_utils/future/enum.Either.html) lets two branches return different future types with the same output type.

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
