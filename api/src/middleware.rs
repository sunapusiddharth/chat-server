use axum::{
    middleware::Next,
    response::Response,
    Request,
};
use tracing::{info, Span};
use std::time::Instant;

pub async fn trace_requests<B>(req: Request<B>, next: Next<B>) -> Response {
    let start = Instant::now();
    let method = req.method().clone();
    let uri = req.uri().clone();

    let span = Span::current();
    span.record("method", &method.as_str());
    span.record("uri", &uri.to_string());

    let response = next.run(req).await;

    let duration = start.elapsed();
    info!(?method, ?uri, ?duration, "Request completed");

    response
}