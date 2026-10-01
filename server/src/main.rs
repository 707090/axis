//! `axis-server` binary entry point.

#[tokio::main]
async fn main() {
    axis_server::run().await;
}
