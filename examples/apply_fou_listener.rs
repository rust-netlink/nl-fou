// SPDX-License-Identifier: MIT

use std::env::args;

use nl_fou::{FouConfig, IpProtocol};

#[tokio::main]
async fn main() {
    env_logger::init();

    let argv: Vec<String> = args().collect();
    if argv.len() < 2 {
        eprintln!("Usage: apply_fou_listener <port>");
        return;
    }
    let port: u16 = argv[1].parse().expect("invalid port");

    let config = FouConfig::direct(port, IpProtocol::Udp);

    let (connection, handle, _) = nl_fou::new_connection().unwrap();
    tokio::spawn(connection);
    handle.apply(&config).await.unwrap();

    println!("Applied listener {config:?}");
    for listener in handle.show().await.unwrap() {
        println!("{listener:?}");
    }
}
