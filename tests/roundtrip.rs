//! End-to-end tests: real snap7-client connects to the mock server and the
//! round-trip is verified, including raw frame logging and CPU profiles.

use std::net::SocketAddr;
use std::time::Duration;

use snap7_client::proto::s7::clock::PlcDateTime;
use snap7_client::proto::s7::header::{Area, TransportSize};
use snap7_client::types::ConnectParams;
use snap7_client::{S7Client, transport::TcpTransport};
use snap7_server::CpuType;
use s7mock::server_rt::ServerRuntime;

fn free_port() -> u16 {
    // Bind a TCP listener on port 0 to get an ephemeral port, then drop it.
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

async fn connect(port: u16) -> S7Client<TcpTransport> {
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let params = ConnectParams {
        rack: 0,
        slot: 1,
        ..Default::default()
    };
    S7Client::connect(addr, params)
        .await
        .expect("client connect failed")
}

#[tokio::test]
async fn read_write_roundtrip() {
    let port = free_port();
    let mut rt = ServerRuntime::new();
    rt.set_cpu_type(CpuType::S71500);
    rt.start(port).expect("server start");

    // UI-side writes are immediately visible to clients.
    rt.store.write_bytes(1, 0, &[0xDE, 0xAD, 0xBE, 0xEF]);
    rt.store.write_bytes(4, 1998, &[0x11, 0x22]); // boundary of db4

    let client = connect(port).await;
    let data = client.db_read(1, 0, 4).await.expect("db_read");
    assert_eq!(&data[..], &[0xDE, 0xAD, 0xBE, 0xEF]);

    let tail = client.db_read(4, 1998, 2).await.expect("db_read tail");
    assert_eq!(&tail[..], &[0x11, 0x22]);

    // Client writes are visible back in the UI store.
    client
        .db_write(2, 10, &[0x12, 0x34, 0x56])
        .await
        .expect("db_write");
    let back = rt.store.read_bytes(2, 10, 3);
    assert_eq!(back, vec![0x12, 0x34, 0x56]);

    // Bit transport reads return the whole byte at the byte address.
    let bit = client
        .read_area(Area::DataBlock, 1, 0, 1, TransportSize::Bit)
        .await
        .expect("bit read");
    assert_eq!(bit[0], 0xDE);

    // Let the poll task drain logs, then verify raw frame logging.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let logs = rt.drain_logs();
    let kinds: Vec<&str> = logs.iter().map(|l| l.kind.as_str()).collect();
    assert!(
        kinds.iter().any(|k| *k == "ConnectRequest"),
        "missing ConnectRequest in {kinds:?}"
    );
    assert!(kinds.iter().any(|k| *k == "ReadVar"), "missing ReadVar");
    assert!(kinds.iter().any(|k| *k == "WriteVar"), "missing WriteVar");
    // Every frame log carries the raw TPKT bytes.
    for l in &logs {
        assert!(!l.raw.is_empty(), "empty raw frame for {}", l.kind);
        assert_eq!(l.raw[0], 0x03, "TPKT version byte missing");
    }

    rt.stop();
}

#[tokio::test]
async fn cpu_profile_drives_order_code() {
    let port = free_port();
    let mut rt = ServerRuntime::new();
    rt.set_cpu_type(CpuType::S71200);
    rt.start(port).expect("server start");

    let client = connect(port).await;
    let code = client.get_order_code().await.expect("order code");
    assert!(
        code.code.starts_with("6ES7 214"),
        "S7-1200 order code mismatch: {}",
        code.code
    );

    rt.stop();

    let port2 = free_port();
    rt.set_cpu_type(CpuType::S71500);
    rt.start(port2).expect("server start");
    let client = connect(port2).await;
    let code = client.get_order_code().await.expect("order code");
    assert!(
        code.code.starts_with("6ES7 511"),
        "S7-1500 order code mismatch: {}",
        code.code
    );
    rt.stop();
}

#[tokio::test]
async fn cpu_state_and_clock_work() {
    let port = free_port();
    let mut rt = ServerRuntime::new();
    rt.start(port).expect("server start");

    let client = connect(port).await;
    let status = client.get_plc_status().await.expect("plc status");
    assert_eq!(status, snap7_client::types::PlcStatus::Run);

    let now = client.read_clock().await.expect("read clock");
    let dt = PlcDateTime {
        year: 2026,
        month: 1,
        day: 15,
        hour: 12,
        minute: 30,
        second: 45,
        millisecond: 123,
        weekday: 4,
    };
    client.set_clock(&dt).await.expect("set clock");
    let _ = now;
    rt.stop();
}

#[tokio::test]
async fn server_stops_cleanly() {
    let port = free_port();
    let mut rt = ServerRuntime::new();
    rt.start(port).expect("server start");
    assert!(rt.is_running());
    rt.stop();
    assert!(!rt.is_running());

    // Port is released: we can bind it again ourselves.
    std::net::TcpListener::bind(format!("127.0.0.1:{port}")).expect("port released");
}