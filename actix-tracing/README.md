# actix-tracing

> Tracing middleware for Actix services.

<!-- prettier-ignore-start -->

[![crates.io](https://img.shields.io/crates/v/actix-tracing?label=latest)](https://crates.io/crates/actix-tracing)
[![Documentation](https://docs.rs/actix-tracing/badge.svg?version=0.1.0)](https://docs.rs/actix-tracing/0.1.0)
![Version](https://img.shields.io/badge/rustc-1.89+-ab6000.svg)
![MIT or Apache 2.0 licensed](https://img.shields.io/crates/l/actix-tracing.svg)
<br />
[![Dependency Status](https://deps.rs/crate/actix-tracing/0.1.0/status.svg)](https://deps.rs/crate/actix-tracing/0.1.0)
![Download](https://img.shields.io/crates/d/actix-tracing.svg)
[![Chat on Discord](https://img.shields.io/discord/771444961383153695?label=chat&logo=discord)](https://discord.gg/NWpN5mmg3x)

<!-- prettier-ignore-end -->

Use [`trace`](https://docs.rs/actix-tracing/latest/actix_tracing/fn.trace.html) to wrap a service factory. For each request, the middleware calls your closure with a reference to the request.

Return `Some(span)` to trace the service call and its response future. Return `None` to skip tracing for that request.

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
