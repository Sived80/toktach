use monitor_core::egress::{
    Egress, EgressError, Limits, Method, Policy, Request, Transport, TransportError,
};
use monitor_http::UreqTransport;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// What the test server does after reading the request.
enum Behaviour {
    Reply(Vec<u8>),
    Silent(Duration),
}

struct Server {
    port: u16,
    requests: Receiver<String>,
    handle: JoinHandle<()>,
}

fn read_request(stream: &mut TcpStream) -> String {
    let mut seen = Vec::new();
    let mut chunk = [0u8; 512];
    while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => seen.extend_from_slice(&chunk[..n]),
        }
    }
    String::from_utf8_lossy(&seen).into_owned()
}

/// Accept exactly one connection on a free local port.
fn serve_once(behaviour: Behaviour) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, requests) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = sender.send(read_request(&mut stream));
        match behaviour {
            Behaviour::Reply(bytes) => {
                let _ = stream.write_all(&bytes);
            }
            Behaviour::Silent(pause) => thread::sleep(pause),
        }
    });
    Server {
        port,
        requests,
        handle,
    }
}

fn http_reply(status_line: &str, extra_headers: &str, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 {status_line}\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

fn limits(max_body: usize) -> Limits {
    Limits {
        timeout: Duration::from_secs(5),
        max_body,
        follow_redirects: false,
    }
}

fn get(port: u16, headers: Vec<(String, String)>) -> Request {
    Request {
        method: Method::Get,
        url: format!("http://127.0.0.1:{port}/api/version"),
        headers,
    }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

#[test]
fn a_get_returns_status_headers_and_body() {
    let server = serve_once(Behaviour::Reply(http_reply(
        "200 OK",
        "X-Remaining: 42\r\n",
        b"{\"ok\":true}",
    )));
    let response = UreqTransport
        .send(&get(server.port, vec![]), &limits(1024))
        .unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"{\"ok\":true}");
    assert_eq!(header(&response.headers, "x-remaining"), Some("42"));
    server.handle.join().unwrap();
}

#[test]
fn the_given_headers_are_sent_and_the_request_line_is_a_get() {
    let server = serve_once(Behaviour::Reply(http_reply("200 OK", "", b"")));
    let request = get(
        server.port,
        vec![
            ("X-Test".into(), "abc".into()),
            ("User-Agent".into(), "monitor-test/1".into()),
        ],
    );
    UreqTransport.send(&request, &limits(1024)).unwrap();
    let seen = server.requests.recv().unwrap().to_ascii_lowercase();
    assert!(seen.starts_with("get /api/version http/1.1"), "{seen}");
    assert!(seen.contains("x-test: abc"), "{seen}");
    assert!(seen.contains("user-agent: monitor-test/1"), "{seen}");
    assert!(!seen.contains("content-length"), "{seen}");
    assert!(!seen.contains("transfer-encoding"), "{seen}");
}

#[test]
fn a_post_goes_out_as_a_post_with_an_empty_body() {
    let server = serve_once(Behaviour::Reply(http_reply("200 OK", "", b"")));
    let mut request = get(server.port, vec![]);
    request.method = Method::Post;
    UreqTransport.send(&request, &limits(1024)).unwrap();
    let seen = server.requests.recv().unwrap().to_ascii_lowercase();
    assert!(seen.starts_with("post /api/version http/1.1"), "{seen}");
    assert!(seen.contains("content-length: 0"), "{seen}");
    assert!(!seen.contains("transfer-encoding"), "{seen}");
}

#[test]
fn a_redirect_is_returned_not_followed() {
    let server = serve_once(Behaviour::Reply(http_reply(
        "302 Found",
        "Location: http://127.0.0.1:9/elsewhere\r\n",
        b"",
    )));
    let response = UreqTransport
        .send(&get(server.port, vec![]), &limits(1024))
        .unwrap();
    assert_eq!(response.status, 302);
    assert_eq!(
        header(&response.headers, "location"),
        Some("http://127.0.0.1:9/elsewhere")
    );
}

#[test]
fn an_error_status_is_a_response_not_an_error() {
    let server = serve_once(Behaviour::Reply(http_reply(
        "429 Too Many Requests",
        "Retry-After: 30\r\n",
        b"slow down",
    )));
    let response = UreqTransport
        .send(&get(server.port, vec![]), &limits(1024))
        .unwrap();
    assert_eq!(response.status, 429);
    assert_eq!(header(&response.headers, "retry-after"), Some("30"));
    assert_eq!(response.body, b"slow down");
}

#[test]
fn a_body_over_the_cap_is_cut_one_byte_past_it() {
    let big = vec![b'x'; 10_000];
    let server = serve_once(Behaviour::Reply(http_reply("200 OK", "", &big)));
    let response = UreqTransport
        .send(&get(server.port, vec![]), &limits(100))
        .unwrap();
    assert_eq!(response.body.len(), 101);
}

#[test]
fn a_body_exactly_at_the_cap_is_kept_whole() {
    let exact = vec![b'y'; 100];
    let server = serve_once(Behaviour::Reply(http_reply("200 OK", "", &exact)));
    let response = UreqTransport
        .send(&get(server.port, vec![]), &limits(100))
        .unwrap();
    assert_eq!(response.body.len(), 100);
}

#[test]
fn a_silent_server_ends_in_a_timeout() {
    let server = serve_once(Behaviour::Silent(Duration::from_secs(3)));
    let short = Limits {
        timeout: Duration::from_millis(300),
        max_body: 1024,
        follow_redirects: false,
    };
    assert_eq!(
        UreqTransport.send(&get(server.port, vec![]), &short).err(),
        Some(TransportError::Timeout)
    );
}

#[test]
fn a_closed_port_is_a_connection_error() {
    // The port of a caller: nobody listens there, and no other test can take it meanwhile.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let caller = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let port = caller.local_addr().unwrap().port();
    // Windows takes two seconds to refuse, and more when the computer is busy.
    let patient = Limits {
        timeout: Duration::from_secs(30),
        ..limits(1024)
    };
    assert_eq!(
        UreqTransport.send(&get(port, vec![]), &patient).err(),
        Some(TransportError::Connection)
    );
}

#[test]
fn https_to_a_plain_text_server_fails_the_handshake_instead_of_talking_plain() {
    let server = serve_once(Behaviour::Reply(http_reply("200 OK", "", b"secret")));
    let mut request = get(server.port, vec![]);
    request.url = format!("https://127.0.0.1:{}/api/version", server.port);
    assert!(UreqTransport.send(&request, &limits(1024)).is_err());
}

fn policy_for(host: &str) -> Policy {
    Policy {
        allowed_hosts: vec![host.into()],
        timeout: Duration::from_secs(5),
        max_body: 1024,
        user_agent: "widget-monitor/0".into(),
    }
}

#[test]
fn through_the_exit_point_the_own_user_agent_is_added() {
    let server = serve_once(Behaviour::Reply(http_reply("200 OK", "", b"{}")));
    let egress = Egress::new(UreqTransport, policy_for("127.0.0.1"));
    let response = egress.send(&get(server.port, vec![])).unwrap();
    assert_eq!(response.status, 200);
    let seen = server.requests.recv().unwrap().to_ascii_lowercase();
    assert!(seen.contains("user-agent: widget-monitor/0"), "{seen}");
}

#[test]
fn through_the_exit_point_an_oversized_body_is_refused() {
    let big = vec![b'z'; 5_000];
    let server = serve_once(Behaviour::Reply(http_reply("200 OK", "", &big)));
    let egress = Egress::new(UreqTransport, policy_for("127.0.0.1"));
    assert_eq!(
        egress.send(&get(server.port, vec![])).err(),
        Some(EgressError::BodyTooLarge)
    );
}

#[test]
fn through_the_exit_point_a_host_not_listed_never_reaches_the_network() {
    let server = serve_once(Behaviour::Silent(Duration::from_millis(500)));
    let egress = Egress::new(UreqTransport, policy_for("example.invalid"));
    assert_eq!(
        egress.send(&get(server.port, vec![])).err(),
        Some(EgressError::HostNotAllowed("127.0.0.1".into()))
    );
    // Nothing was sent: the server never saw a request.
    assert!(server
        .requests
        .recv_timeout(Duration::from_millis(300))
        .is_err());
}

#[test]
fn a_long_body_is_told_as_it_comes_and_can_be_stopped() {
    let big = vec![b'x'; 300_000];
    let server = serve_once(Behaviour::Reply(http_reply("200 OK", "", &big)));
    let mut heard = vec![];
    let whole = UreqTransport.receive(
        &get(server.port, vec![]),
        &limits(400_000),
        &mut |got, total| {
            heard.push((got, total));
            true
        },
    );
    assert_eq!(whole.unwrap().body.len(), 300_000);
    assert!(heard.len() > 1);
    assert!(heard.is_sorted_by_key(|(got, _)| *got));
    assert_eq!(heard.last(), Some(&(300_000, Some(300_000))));

    let server = serve_once(Behaviour::Reply(http_reply("200 OK", "", &big)));
    let mut times = 0;
    let stopped =
        UreqTransport.receive(&get(server.port, vec![]), &limits(400_000), &mut |_, _| {
            times += 1;
            false
        });
    assert_eq!(stopped.err(), Some(TransportError::Stopped));
    assert_eq!(times, 1);
}

#[test]
fn a_body_cut_short_is_an_error() {
    let mut reply = http_reply("200 OK", "", &[b'x'; 1000]);
    reply.truncate(reply.len() - 10);
    let server = serve_once(Behaviour::Reply(reply));
    let cut = UreqTransport.send(&get(server.port, vec![]), &limits(5000));
    assert_eq!(cut.err(), Some(TransportError::Connection));
}

#[test]
fn a_slow_body_is_told_at_every_arrival() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        read_request(&mut stream);
        let head = b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\n";
        stream.write_all(head).unwrap();
        for _ in 0..2 {
            stream.write_all(&[b'x'; 10]).unwrap();
            thread::sleep(Duration::from_millis(200));
        }
    });
    let mut heard = vec![];
    let whole = UreqTransport.receive(&get(port, vec![]), &limits(100), &mut |got, _| {
        heard.push(got);
        true
    });
    assert_eq!(whole.unwrap().body.len(), 20);
    assert_eq!(heard, [10, 20]);
    handle.join().unwrap();
}
