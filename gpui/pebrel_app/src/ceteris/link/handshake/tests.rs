use std::net::{TcpListener, TcpStream};
use std::thread;

use super::*;

fn auth() -> Message {
    Message::Auth {
        name: "client".into(),
        version: "test".into(),
        client_id: "c1".into(),
        features: vec![message::FEATURE_DEFLATE.into()],
    }
}

fn auth_ok() -> Message {
    Message::AuthOk { host_name: "host".into(), version: "test".into(), features: vec![] }
}

/// Runs `host_side` on an accepted loopback socket and returns its result
/// next to the client's.
fn pair<H, C, A, B>(host_side: H, client_side: C) -> (A, B)
where
    H: FnOnce(TcpStream) -> A + Send + 'static,
    C: FnOnce(TcpStream) -> B,
    A: Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let host = thread::spawn(move || host_side(listener.accept().unwrap().0));
    let client = client_side(TcpStream::connect(addr).unwrap());
    (host.join().unwrap(), client)
}

#[test]
fn a_matching_token_establishes_both_directions() {
    let (host, client) = pair(
        |mut stream| {
            let established = host(&mut stream, "secret").unwrap();
            assert!(matches!(established.peer, Message::Auth { ref client_id, .. } if client_id == "c1"));
            let mut writer =
                SecureWriter::new(stream.try_clone().unwrap(), established.send, true);
            writer.send(&auth_ok()).unwrap();
            let mut reader = SecureReader::new(stream.try_clone().unwrap(), established.receive);
            let (message, _) = reader.recv().unwrap().unwrap();
            writer.send(&Message::Pong { t: match message { Message::Ping { t } => t, _ => 0 } }).unwrap();
            let big = Message::Output { pane: 1, seq: 10_000, data: message::Bytes(vec![b'x'; 10_000]) };
            writer.send(&big).unwrap()
        },
        |mut stream| {
            let established = client(&mut stream, "secret", &auth()).unwrap();
            assert!(matches!(established.peer, Message::AuthOk { .. }));
            let mut writer =
                SecureWriter::new(stream.try_clone().unwrap(), established.send, true);
            writer.send(&Message::Ping { t: 42 }).unwrap();
            let mut reader = SecureReader::new(stream, established.receive);
            assert_eq!(reader.recv().unwrap().unwrap().0, Message::Pong { t: 42 });
            let (big, wire) = reader.recv().unwrap().unwrap();
            assert!(matches!(big, Message::Output { ref data, .. } if data.0.len() == 10_000));
            wire
        },
    );
    assert_eq!(host, client, "both sides count the same wire bytes");
    assert!(client < 1_000, "10 kB of one byte must travel deflated, got {client}");
}

#[test]
fn a_wrong_token_is_silent_on_the_host_and_named_on_the_client() {
    let (host, client) = pair(
        |mut stream| {
            let result = host(&mut stream, "host-token");
            // The caller closes without a word.
            drop(stream);
            result.err().map(|failure| failure.to_string())
        },
        |mut stream| client(&mut stream, "client-token", &auth()).err().unwrap(),
    );
    assert!(host.unwrap().contains("token"));
    assert!(matches!(client, LinkFailure::Token), "{client}");
}

#[test]
fn an_electron_client_gets_a_readable_error() {
    let (host, reply) = pair(
        |mut stream| host(&mut stream, "t").err().unwrap(),
        |mut stream| {
            let hello = HandshakeMessage::Hello {
                link_version: 2,
                message_set: None,
                client_public_key: b64(&[1u8; 32]),
                client_nonce: b64(&[2u8; NONCE_BYTES]),
            };
            send_plain(&mut stream, &hello).unwrap();
            recv_plain(&mut stream).unwrap()
        },
    );
    assert!(matches!(host, LinkFailure::ElectronPeer));
    match reply {
        HandshakeMessage::HandshakeError { code, message } => {
            assert_eq!(code, "version-mismatch");
            assert!(message.contains("new Ceteris"), "{message}");
        },
        other => panic!("expected handshake-error, got {other:?}"),
    }
}

#[test]
fn an_electron_host_is_recognised_before_auth() {
    let (_, client) = pair(
        |mut stream| {
            let _ = recv_plain(&mut stream).unwrap();
            let ack = HandshakeMessage::HelloAck {
                link_version: 2,
                message_set: None,
                server_public_key: b64(&[3u8; 32]),
                server_nonce: b64(&[4u8; NONCE_BYTES]),
            };
            send_plain(&mut stream, &ack).unwrap();
        },
        |mut stream| client(&mut stream, "t", &auth()).err().unwrap(),
    );
    assert!(matches!(client, LinkFailure::ElectronPeer));
}

#[test]
fn another_message_set_is_a_version_failure() {
    let (_, client) = pair(
        |mut stream| {
            let _ = recv_plain(&mut stream).unwrap();
            let ack = HandshakeMessage::HelloAck {
                link_version: 2,
                message_set: Some("ceteris-next/99".into()),
                server_public_key: b64(&[3u8; 32]),
                server_nonce: b64(&[4u8; NONCE_BYTES]),
            };
            send_plain(&mut stream, &ack).unwrap();
        },
        |mut stream| client(&mut stream, "t", &auth()).err().unwrap(),
    );
    match client {
        LinkFailure::Version { theirs, .. } => assert!(theirs.contains("/99")),
        other => panic!("expected a version failure, got {other}"),
    }
}

#[test]
fn an_http_server_is_not_mistaken_for_a_host() {
    let (_, client) = pair(
        |mut stream| {
            let _ = read_frame(&mut stream, 4096);
            stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").unwrap();
        },
        |mut stream| client(&mut stream, "t", &auth()).err().unwrap(),
    );
    assert!(client.to_string().contains("HTTP"), "{client}");
}

#[test]
fn a_rejected_auth_carries_the_hosts_reason() {
    let (_, client) = pair(
        |mut stream| {
            let established = host(&mut stream, "t").unwrap();
            let mut writer = SecureWriter::new(stream, established.send, false);
            writer
                .send(&Message::AuthRejected { code: "busy".into(), message: "8 clients".into() })
                .unwrap();
        },
        |mut stream| client(&mut stream, "t", &auth()).err().unwrap(),
    );
    assert!(matches!(client, LinkFailure::Refused { ref code, .. } if code == "busy"));
}
