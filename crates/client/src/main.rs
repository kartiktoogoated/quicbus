use anyhow::{Context, Result};
use protocol::{MAX_FRAME, decode_frame_body, msg};
use quinn::{ClientConfig, Endpoint};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::AsyncReadExt;
use tracing::info;

fn main() {
    println!("hi");
}
