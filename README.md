# Laravel Health Check

Add a dependency readiness endpoint to a Laravel Rust 0.2 app. Keep Laravel's built-in
`/up` endpoint for process liveness. A readiness check returns HTTP 200 only when every
configured dependency probe succeeds. Any failed, panicking, or timed-out probe yields
HTTP 503 without exposing dependency names or internal errors.

## Install

Add this dependency to your application's `Cargo.toml`:

```toml
byteminus-laravel-health-check = { git = "https://github.com/byteminus/laravel-health-check", tag = "v1.0.0" }
```

## Register

Add the provider and route to your application's existing configuration. This example uses
a shared startup flag. In an application with external dependencies, add inexpensive
asynchronous probes for the dependencies required to accept traffic. Probe tasks
inherit Laravel’s application context, so framework helpers remain available.

```rust
use byteminus_laravel_health_check::{Readiness, ReadinessProvider, readiness};
use laravel::foundation::{Application, ApplicationBuilder};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::Duration;

pub fn configure(startup_finished: Arc<AtomicBool>) -> ApplicationBuilder {
    let checks = Readiness::new().with_probe(Duration::from_millis(250), move || {
        let startup_finished = Arc::clone(&startup_finished);
        async move { startup_finished.load(Ordering::Acquire) }
    });

    Application::configure()
        .with_providers(|providers| {
            providers.add(ReadinessProvider(checks));
        })
        .with_routing(|routes, _| {
            routes.web(|route| {
                route.get("/ready", readiness);
            });
        })
}
```

Keep probes cooperative and nonblocking so deadlines can take effect. Empty groups fail
closed. Probes run per request, so choose a polling interval appropriate for their cost
and reserve the endpoint for infrastructure traffic where possible.

Run `cargo test --all-targets` to check failure, timeout, and Laravel route behavior.

MIT license. A Byteminus community package.
