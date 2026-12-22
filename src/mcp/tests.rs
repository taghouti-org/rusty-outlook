use super::*;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

fn start() -> Result<(Server, mpsc::Receiver<Request>)> {
    let (commands, requests) = mpsc::channel();
    let access = Access {
        account: "Test".into(),
        token: secret()?,
        open_unread: false,
    };
    Ok((Server::start(access, commands, 0)?, requests))
}

fn post(port: u16, host: &str, token: &str, extra: &str, body: Value) -> Result<(u16, String)> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    stream.set_read_timeout(Some(Duration::from_secs(25)))?;
    let body = body.to_string();
    write!(stream,"POST /mcp HTTP/1.1\r\nHost: {host}:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n{extra}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len())?;
    let mut text = String::new();
    stream.read_to_string(&mut text)?;
    let (headers, body) = text.split_once("\r\n\r\n").context("missing response")?;
    let status = headers
        .split_whitespace()
        .nth(1)
        .context("missing status")?
        .parse::<u16>()?;
    Ok((status, body.to_owned()))
}

fn rpc(server: &Server, method: &str, params: Value) -> Result<Value> {
    let body = json!({"jsonrpc":"2.0","id":3,"method":method,"params":params});
    let (code, data) = post(server.port, "127.0.0.1", server.token(), "", body)?;
    ensure!(code == 200, "HTTP {code} for {method}: {data}");
    Ok(serde_json::from_str::<Value>(&data)?)
}

fn tool(server: &Server, name: &str, args: Value) -> Result<Value> {
    let data = rpc(server, "tools/call", json!({"name":name,"arguments":args}))?;
    ensure!(
        data["error"].is_null() && data["result"]["isError"] != true,
        "{name}: {data}"
    );
    Ok(data["result"]["structuredContent"].clone())
}

#[test]
fn mcp_binds_locally_and_revokes_access() -> Result<()> {
    let (server, requests) = start()?;
    let port = server.port;
    let token = server.token();
    assert_eq!(post(port, "127.0.0.1", "wrong", "", json!({}))?.0, 401);
    assert_eq!(
        post(
            port,
            "127.0.0.1",
            token,
            "Origin: https://example.org\r\n",
            json!({})
        )?
        .0,
        403
    );
    assert_eq!(
        post(port, "untrusted.example", token, "", json!({}))?.0,
        403
    );
    assert_eq!(
        post(
            port,
            "127.0.0.1",
            token,
            "Authorization: Bearer other\r\n",
            json!({})
        )?
        .0,
        401
    );
    let response = rpc(
        &server,
        "initialize",
        json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"mail-test","version":"1"}}),
    )?;
    assert_eq!(response["result"]["serverInfo"]["name"], "rusty-outlook");
    let (code, discovery) = post(
        port,
        "127.0.0.1",
        token,
        "MCP-Protocol-Version: 2026-07-28\r\nMcp-Method: server/discover\r\n",
        json!({"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},"io.modelcontextprotocol/clientCapabilities":{}}}}),
    )?;
    assert_eq!(code, 200);
    assert!(discovery.contains("rusty-outlook"), "{discovery}");
    let listing = rpc(&server, "tools/list", json!({}))?;
    let mut names = listing["result"]["tools"]
        .as_array()
        .context("missing tools")?
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(
        names,
        [
            "get_message",
            "list_calendar",
            "list_folders",
            "list_messages",
            "search_messages"
        ]
    );
    for (name, args) in [
        ("send", json!({})),
        ("list_messages", json!({"folder":"../../other"})),
        ("search_messages", json!({"query":"  "})),
        ("get_message", json!({"message_id":"real-id"})),
        ("list_calendar", json!({"date":"not a date"})),
        ("list_messages", json!({"limit":1000})),
        (
            "get_message",
            json!({"message_id":"x".repeat(43),"open_unread":true}),
        ),
    ] {
        let response = rpc(&server, "tools/call", json!({"name":name,"arguments":args}))?;
        assert!(
            response["result"]["isError"] == true || !response["error"].is_null(),
            "{response}"
        );
    }
    assert!(requests.try_recv().is_err());
    drop(server);
    // A program that another test is starting can hold a copy of the socket for an instant.
    let closed = (0..50).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err()
    });
    assert!(closed, "the port stayed open");
    Ok(())
}

#[test]
fn revocation_cancels_pending_reads_and_rejects_overlapping_queries() -> Result<()> {
    let (server, requests) = start()?;
    let token = server.token().to_owned();
    let port = server.port;
    let client = std::thread::spawn(move || {
        let body = json!({"jsonrpc":"2.0","id":4,"method":"tools/call",
            "params":{"name":"list_messages","arguments":{}}});
        post(port, "127.0.0.1", &token, "", body)
    });
    let Request::Mcp(call) = requests.recv_timeout(Duration::from_secs(5))? else {
        panic!("missing mailbox request")
    };
    assert!(!call.reply.is_closed());
    let busy = rpc(
        &server,
        "tools/call",
        json!({"name":"list_folders","arguments":{}}),
    )?;
    assert_eq!(busy["result"]["isError"], true);
    assert!(requests.try_recv().is_err());
    drop(server);
    assert!(call.reply.is_closed());
    assert!(client.join().unwrap().is_err());
    Ok(())
}

pub(crate) fn read_synthetic_mailbox(session: &mut crate::session::OutlookSession) -> Result<()> {
    let (mut server, requests) = start()?;
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || {
            while let Ok(Request::Mcp(call)) = requests.recv() {
                let response = session.lookup(call.query, &call.open_unread, &call.reply);
                let _ = call.reply.send(response);
            }
        });
        let result = (|| -> Result<()> {
            let folders = tool(&server, "list_folders", json!({}))?;
            assert!(folders["folders"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["key"] == "inbox"));
            let listing = tool(&server, "list_messages", json!({"limit":1}))?;
            let first = &listing["messages"][0];
            assert_eq!(first["subject"], "Meeting");
            assert_eq!(first["is_read"], false);
            let id = first["message_id"].clone();
            assert_ne!(id, "sample");
            let body = tool(&server, "get_message", json!({"message_id":id}))?;
            assert_eq!(body["preview_only"], true);
            assert!(body.get("text").is_none());
            server.set_unread(&Settings::default(), true)?;
            let body = tool(&server, "get_message", json!({"message_id":id}))?;
            assert_eq!(body["text"], "Sample text");
            server.set_unread(&Settings::default(), false)?;
            let results = tool(&server, "search_messages", json!({"query":"old"}))?;
            assert_eq!(results["messages"][0]["subject"], "Old mail");
            let body = tool(
                &server,
                "get_message",
                json!({"message_id":results["messages"][0]["message_id"]}),
            )?;
            assert_eq!(body["text"], "Sample text");
            let week = tool(&server, "list_calendar", json!({}))?;
            assert_eq!(week["events"].as_array().unwrap().len(), 5);
            assert!(week.to_string().contains("Standup"));
            Ok(())
        })();
        drop(server);
        worker.join().unwrap();
        result
    })
}
