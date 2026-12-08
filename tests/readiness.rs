use byteminus_laravel_health_check::{Readiness, ReadinessProvider, readiness};
use laravel::testing::prelude::*;
use std::future::pending;
use std::time::Duration;

const DEADLINE: Duration = Duration::from_secs(1);

#[tokio::test]
async fn every_probe_must_pass() {
    let healthy = Readiness::new().with_probe(DEADLINE, || async { true });
    let unhealthy = healthy.clone().with_probe(DEADLINE, || async { false });

    assert!(healthy.is_ready().await);
    assert!(!unhealthy.is_ready().await);
    assert!(!Readiness::new().is_ready().await);
}

#[tokio::test(start_paused = true)]
async fn a_pending_probe_expires() {
    let checks = Readiness::new().with_probe(DEADLINE, pending::<bool>);
    assert!(!checks.is_ready().await);
}

#[tokio::test]
async fn a_panicking_probe_fails() {
    let checks = Readiness::new().with_probe(DEADLINE, || async { panic!("probe panic") });
    assert!(!checks.is_ready().await);
}

fn app_with_checks(checks: Readiness) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(ReadinessProvider(checks));
        })
        .with_routing(|routes, _| {
            routes.web(|route| {
                route.get("/ready", readiness);
            });
        })
        .create()
}

fn healthy_app() -> Application {
    app_with_checks(Readiness::new().with_probe(DEADLINE, || async {
        laravel::context::Context::current().is_some()
    }))
}

fn unhealthy_app() -> Application {
    app_with_checks(Readiness::new().with_probe(DEADLINE, || async { false }))
}

#[laravel::test(app = healthy_app)]
async fn ready_route_returns_success(app: Application) {
    app.get("/ready")
        .await
        .assert_ok()
        .assert_header("cache-control", "no-store");
}

#[laravel::test(app = unhealthy_app)]
async fn ready_route_returns_unavailable(app: Application) {
    app.get("/ready")
        .await
        .assert_status(503)
        .assert_header("cache-control", "no-store");
}
