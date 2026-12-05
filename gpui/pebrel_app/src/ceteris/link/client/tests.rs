use super::*;

fn events_for(address: String) -> (Connection, Receiver<ClientEvent>) {
    let (sender, receiver) = mpsc::channel();
    let sender = Mutex::new(sender);
    let connection = Connection::open(
        ClientOptions {
            address,
            token: "t".into(),
            name: "c".into(),
            version: "0".into(),
            client_id: "id".into(),
        },
        Box::new(move |event| {
            let _ = sender.lock().unwrap().send(event);
        }),
    )
    .unwrap();
    (connection, receiver)
}

#[test]
fn a_closed_port_is_retried_with_backoff() {
    // Bind and drop to get a port nobody listens on.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let (connection, events) = events_for(format!("127.0.0.1:{port}"));
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut retries = Vec::new();
    while retries.len() < 2 {
        match events.recv_timeout(deadline.saturating_duration_since(Instant::now())).unwrap() {
            ClientEvent::State(ClientState::Retrying { attempt, delay_ms, .. }) => {
                retries.push((attempt, delay_ms));
            },
            ClientEvent::State(ClientState::Failed { error }) => panic!("a closed port is not fatal: {error}"),
            _ => {},
        }
    }
    assert_eq!(retries[0].0, 0);
    assert!((400..=600).contains(&retries[0].1), "{retries:?}");
    assert!((800..=1_200).contains(&retries[1].1), "{retries:?}");
    drop(connection);
}

#[test]
fn input_without_a_connection_is_refused() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let (connection, _events) = events_for(format!("127.0.0.1:{port}"));
    assert!(!connection.input(1, b"x".to_vec()));
    let result = connection.command("tab.new", Value::Null).recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(result.unwrap_err().contains("not connected"));
}

#[test]
fn only_answers_retrying_cannot_change_are_fatal() {
    assert!(fatal(&LinkFailure::Token));
    assert!(fatal(&LinkFailure::ElectronPeer));
    assert!(!fatal(&LinkFailure::Io(io::Error::from(io::ErrorKind::ConnectionRefused))));
    assert!(!fatal(&LinkFailure::Protocol("x".into())));
}
