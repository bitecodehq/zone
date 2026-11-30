//! Starting a `zone-server` replica for a test, on a port another server may already hold.

use sqlx::ConnectOptions;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::common::Database;
use crate::common::replica::{Environment, Replica};
use crate::common::stub_litellm::StubLitellm;

const PREFIX: &str = "replica_startup";
const HEALTHY: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

/// A server that answers every request on its port as a healthy replica would.
async fn impostor() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the impostor binds");
    let port = listener
        .local_addr()
        .expect("the impostor's address")
        .port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut request = [0; 1024];
                let _ = stream.read(&mut request).await;
                let _ = stream.write_all(HEALTHY).await;
            });
        }
    });
    port
}

#[tokio::test]
async fn a_replica_whose_port_another_server_holds_starts_on_another_port() {
    let database = Database::new(PREFIX).await;
    let litellm = StubLitellm::start().await;
    let url = database.pool.connect_options().to_url_lossy().to_string();
    let environment = Environment::new(url, litellm.url());
    let taken = impostor().await;

    let replica = Replica::start_from(&environment, taken).await;

    assert_ne!(
        replica.port(),
        taken,
        "the replica took the other server's answer for its own"
    );
    let (status, _) = replica.get("/health", None).await;
    assert!(status.is_success(), "the replica answers on its own port");
}
