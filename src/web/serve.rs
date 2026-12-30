//! Listens for browsers and phones, and stops without cutting anyone off.

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{ConnectInfo, Request};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::time::{sleep, timeout};
use tower_service::Service;

/// How long a connection may take to say what it wants, and stay open with
/// nothing to say. Without it, silent ones would pile up.
const PATIENCE: Duration = Duration::from_secs(60);

/// How long answers under way may take once the server stops.
const LAST_WORDS: Duration = Duration::from_secs(5);

/// More connections than this wait their turn. Each may be sending a form or
/// a log of a few megabytes.
const AT_ONCE: usize = 500;

/// Answers connections with `router` until `stop` is done.
pub async fn serve(listener: TcpListener, router: Router, stop: impl Future<Output = ()>) {
    let mut http = http1::Builder::new();
    http.timer(TokioTimer::new()).header_read_timeout(PATIENCE);
    let open = GracefulShutdown::new();
    let places = Arc::new(Semaphore::new(AT_ONCE));
    tokio::pin!(stop);
    loop {
        // Never closed, so there is always a place in the end.
        let next = async {
            let place = places.clone().acquire_owned().await;
            (place, listener.accept().await)
        };
        let (place, accepted) = tokio::select! {
            next = next => next,
            () = &mut stop => break,
        };
        let Ok((stream, from)) = accepted else {
            // Most often too many open files. Some close in a moment.
            sleep(Duration::from_millis(100)).await;
            continue;
        };
        let router = router.clone();
        let answer = hyper::service::service_fn(move |mut request: Request<Incoming>| {
            request
                .extensions_mut()
                .insert(ConnectInfo::<SocketAddr>(from));
            router.clone().call(request)
        });
        let connection = open.watch(http.serve_connection(TokioIo::new(stream), answer));
        tokio::spawn(async move {
            // It ends when the caller leaves, which is no error of ours.
            let _ = connection.await;
            drop(place);
        });
    }
    drop(listener);
    let _ = timeout(LAST_WORDS, open.shutdown()).await;
}
