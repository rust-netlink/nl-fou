// SPDX-License-Identifier: MIT

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("debug"),
    )
    .init();

    let session = nl_fou::FouSession::new().unwrap();

    for listener in session.handle().show().await.unwrap() {
        println!("{listener:?}");
    }
}
