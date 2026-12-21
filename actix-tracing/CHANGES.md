# Changes

## Unreleased

## 0.2.0

- Update `actix-service` dependency to `2`.
- Use `actix_utils::future::Either` for the future returned by `TracingService::call`.
- Use `core::future::Ready` for the future returned by `TracingTransform::new_transform()`.
- Minimum supported Rust version (MSRV) is now 1.89.

## 0.1.0

- Initial release
