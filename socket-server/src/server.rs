use socket2::{Socket, Domain, Type, Protocol};
use std::net::TcpListener;
use tokio::net::TcpListener as TokioTcpListener;

pub async fn start_server(addr: SocketAddr, cm: Arc<ConnectionManager>) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Create socket with SO_REUSEPORT + TCP_NODELAY
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
    socket.set_reuse_port(true)?;
    socket.set_nodelay(true)?;
    socket.bind(&addr.into())?;
    socket.listen(1024)?;

    let std_listener = socket.into();
    let listener = TokioTcpListener::from_std(std_listener)?;

    info!("WebSocket server listening on {} with SO_REUSEPORT + TCP_NODELAY", addr);

    let make_svc = make_service_fn(move |_conn| {
        let cm = cm.clone();
        async move {
            Ok::<_, hyper::Error>(service_fn(move |req: Request<Body>| {
                let cm = cm.clone();
                async move {
                    match req.uri().path() {
                        "/ws" => ws_handler(req, cm).await.map_err(|e| {
                            error!("WS handler error: {}", e);
                            hyper::Error::from(std::io::Error::new(std::io::ErrorKind::Other, "handler failed"))
                        }),
                        _ => Ok(Response::builder()
                            .status(StatusCode::NOT_FOUND)
                            .body(Body::from("Not Found"))
                            .unwrap()),
                    }
                }
            }))
        }
    });

    let server = Server::builder(hyper::server::accept::from_stream(TcpListenerStream::new(listener)))
        .serve(make_svc);

    server.await?;

    Ok(())
}

// Helper to convert std TcpListener to Stream
struct TcpListenerStream {
    listener: TokioTcpListener,
}

impl TcpListenerStream {
    fn new(listener: TokioTcpListener) -> Self {
        Self { listener }
    }
}

impl futures_util::stream::Stream for TcpListenerStream {
    type Item = std::io::Result<tokio::net::TcpStream>;

    fn poll_next(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Self::Item>> {
        use std::task::Poll;
        match self.listener.poll_accept(cx) {
            Poll::Ready(Ok((stream, _))) => Poll::Ready(Some(Ok(stream))),
            Poll::Ready(Err(e)) => Poll::Ready(Some(Err(e))),
            Poll::Pending => Poll::Pending,
        }
    }
}