//! Dependency readiness for Laravel Rust applications.
#![forbid(unsafe_code)]

use laravel::container::{Inject, Registrar};
use laravel::context::Context;
use laravel::foundation::ServiceProvider;
use laravel::prelude::{IntoResponse, Response, StatusCode};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinSet;
use tokio::time::timeout;

type ProbeFuture = Pin<Box<dyn Future<Output = bool> + Send>>;
type RunProbe = Arc<dyn Fn() -> ProbeFuture + Send + Sync>;

#[derive(Clone)]
struct Probe {
    deadline: Duration,
    run: RunProbe,
}

/// Asynchronous dependency probes evaluated together for each readiness request.
#[derive(Clone, Default)]
pub struct Readiness {
    probes: Vec<Probe>,
}

impl Readiness {
    /// Starts without probes. An empty readiness group reports unavailable.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a cooperative asynchronous probe. Return false for a failed dependency.
    /// A zero duration marks the probe unavailable without running it.
    #[must_use]
    pub fn with_probe<F, Fut>(mut self, deadline: Duration, probe: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = bool> + Send + 'static,
    {
        self.probes.push(Probe {
            deadline,
            run: Arc::new(move || Box::pin(probe())),
        });
        self
    }

    /// Reports true only when a nonempty group has passed every probe in time.
    /// Cancels outstanding probes when a failure is observed or the caller drops the check.
    pub async fn is_ready(&self) -> bool {
        if self.probes.is_empty() {
            return false;
        }

        let mut tasks = JoinSet::new();
        let context = Context::current();
        for probe in self.probes.iter().cloned() {
            let check = async move {
                !probe.deadline.is_zero()
                    && matches!(
                        timeout(probe.deadline, async { (probe.run)().await }).await,
                        Ok(true)
                    )
            };
            if let Some(context) = context.clone() {
                tasks.spawn(context.scope(check));
            } else {
                tasks.spawn(check);
            }
        }

        while let Some(result) = tasks.join_next().await {
            if !matches!(result, Ok(true)) {
                return false;
            }
        }

        true
    }
}

/// Registers the readiness group for injection. The application chooses the route path.
pub struct ReadinessProvider(pub Readiness);

impl ServiceProvider for ReadinessProvider {
    fn register(&self, app: &mut Registrar) {
        app.instance(self.0.clone());
    }
}

/// Returns a non-cacheable 200 or 503 with no dependency names or error details.
pub async fn readiness(checks: Inject<Readiness>) -> Response {
    let result = if checks.is_ready().await {
        (StatusCode::OK, "ready")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "not ready")
    };

    result
        .into_response()
        .with_header("cache-control", "no-store")
}
