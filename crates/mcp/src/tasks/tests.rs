#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]
use super::*;

fn request(e: &mut Engine, s: &mut McpSession, method: &str, params: Value) -> Value {
    mcp_handle(&json!({"jsonrpc":"2.0","id":7,"method":method,"params":params}).to_string(), e, s).unwrap()
}

fn open(read_only: bool) -> (Engine, McpSession) {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({"name":"Station"})).unwrap();
    // Approximate ILRS coordinates. A stationary site has zero ECEF velocity.
    e.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    let mut s = McpSession { tools: mcp_tools(&e, read_only), version: MCP_LEGACY, tasks: Registry::default() };
    let reply = request(&mut e, &mut s, "initialize", json!({"protocolVersion":MCP_TASKS}));
    assert!(reply["result"]["capabilities"]["tasks"]["cancel"].is_object());
    (e, s)
}

fn args() -> Value {
    json!({"name":"propagate.track","arguments":{"name":"YARL","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37},"task":{}})
}

fn submit(e: &mut Engine, s: &mut McpSession, v: Value) -> Value {
    let response = request(e, s, "tools/call", v);
    let task = &response["result"]["task"];
    assert_eq!(task["status"], "working", "{response}");
    chrono::DateTime::parse_from_rfc3339(task["createdAt"].as_str().unwrap()).unwrap();
    assert_eq!(task["createdAt"], task["lastUpdatedAt"]);
    assert_eq!(task["taskId"].as_str().unwrap().len(), 32);
    assert_eq!(response["result"]["_meta"]["io.modelcontextprotocol/related-task"]["taskId"], task["taskId"]);
    task.clone()
}

#[test]
fn native_task_wait_poll_replay_expiry_and_isolation() {
    let (mut e, mut s) = open(true);
    let mut v = args();
    v["task"]["ttl"] = json!(u64::MAX);
    let task = submit(&mut e, &mut s, v);
    assert_eq!(task["ttl"], MAX_TTL_MS);
    let params = json!({"taskId":task["taskId"],"_meta":{"io.modelcontextprotocol/related-task":{"taskId":"ignored"}}});
    let (mut second, mut other) = open(true);
    for op in ["tasks/get", "tasks/cancel", "tasks/result"] {
        assert_eq!(request(&mut second, &mut other, op, params.clone())["error"]["code"], -32602);
    }
    assert_eq!(request(&mut e, &mut s, "ping", json!({}))["result"], json!({}));
    let poll = request(&mut e, &mut s, "tasks/get", params.clone());
    assert!(matches!(poll["result"]["status"].as_str(), Some("working" | "completed")));
    let result = request(&mut e, &mut s, "tasks/result", params.clone());
    assert_eq!(result["result"]["_meta"]["io.modelcontextprotocol/related-task"]["taskId"], task["taskId"]);
    let direct = request(&mut e, &mut s, "tools/call", json!({"name":"propagate.track","arguments":args()["arguments"]}));
    for key in ["content", "structuredContent", "isError"] {
        assert_eq!(result["result"][key], direct["result"][key]);
    }
    assert_eq!(result["result"]["structuredContent"]["points"][0]["velocityKmS"], json!([0., 0., 0.]));
    assert_eq!(request(&mut e, &mut s, "tasks/get", params.clone())["result"]["status"], "completed");
    assert_eq!(request(&mut e, &mut s, "tasks/cancel", params.clone())["error"]["code"], -32602);
    assert_eq!(request(&mut e, &mut s, "tasks/result", params.clone()), result);
    request(&mut e, &mut s, "initialize", json!({"protocolVersion":MCP_TASKS}));
    assert_eq!(request(&mut e, &mut s, "tasks/result", params)["error"]["code"], -32602);
    let mut brief = args();
    brief["task"]["ttl"] = json!(1);
    let next = submit(&mut e, &mut s, brief);
    assert_eq!(next["ttl"], 1000);
    assert_ne!(next["taskId"], task["taskId"]);
    std::thread::sleep(Duration::from_millis(1010));
    assert_eq!(request(&mut e, &mut s, "tasks/get", next)["error"]["code"], -32602);
    assert!(s.tasks.0.is_empty());
}

#[test]
fn native_task_cancel_and_reject_unsafe_requests() {
    for read in [false, true] {
        let (mut e, mut s) = open(read);
        for bad in [json!(null), json!(false), json!({"ttl":-1}), json!({"ttl":"60000"}), json!({"ttl":0.1})] {
            let mut arg = args();
            arg["task"] = bad;
            assert_eq!(request(&mut e, &mut s, "tools/call", arg)["error"]["code"], -32602);
        }
        for name in ["scenario.new", "scenario.set", "report.generate", "object.state", "timeline.remove"] {
            let response = request(&mut e, &mut s, "tools/call", json!({"name":name,"arguments":{"name":"forbidden"},"task":{}}));
            let unavailable = read && name != "object.state";
            assert_eq!(response["error"]["code"], if unavailable { -32602 } else { -32601 });
        }
        assert!(s.tasks.0.is_empty());
        let task = submit(&mut e, &mut s, args());
        assert_eq!(task["ttl"], DEFAULT_TTL_MS);
        let q = json!({"taskId":task["taskId"]});
        let cancelled = request(&mut e, &mut s, "tasks/cancel", q.clone());
        assert_eq!(cancelled["result"]["status"], "cancelled");
        assert_eq!(request(&mut e, &mut s, "tasks/cancel", q.clone())["error"]["code"], -32602);
        let reply = request(&mut e, &mut s, "tasks/result", q.clone());
        assert_eq!(reply["result"]["isError"], true);
        assert_eq!(reply["result"]["structuredContent"]["class"], "analysis_cancelled");
        assert_eq!(request(&mut e, &mut s, "tasks/get", q), cancelled);
        assert_eq!(request(&mut e, &mut s, "tasks/list", json!({}))["error"]["code"], -32601);
    }
}

#[test]
fn native_task_stale_and_protocol_errors_survive_retrieval() {
    let (mut e, mut s) = open(false);
    let task = submit(&mut e, &mut s, args());
    let edited = request(&mut e, &mut s, "tools/call", json!({"name":"scenario.set","arguments":{"startMinutes":233,"stopMinutes":251}}));
    assert_eq!(edited["result"]["isError"], false);
    let q = json!({"taskId":task["taskId"]});
    let reply = request(&mut e, &mut s, "tasks/result", q.clone());
    assert_eq!(reply["result"]["structuredContent"]["class"], "stale_analysis");
    assert_eq!(request(&mut e, &mut s, "tasks/get", q)["result"]["status"], "failed");
    let mut bad = args();
    bad["arguments"]["step"] = json!(1);
    let task = submit(&mut e, &mut s, bad);
    let q = json!({"taskId":task["taskId"]});
    let error = request(&mut e, &mut s, "tasks/result", q.clone());
    assert_eq!(error["error"]["code"], -32602);
    assert_eq!(error["error"]["data"]["class"], "invalid_params");
    assert_eq!(error["error"]["data"]["_meta"]["io.modelcontextprotocol/related-task"]["taskId"], task["taskId"]);
    assert_eq!(request(&mut e, &mut s, "tasks/get", q.clone())["result"]["status"], "failed");
    assert_eq!(request(&mut e, &mut s, "tasks/result", q), error);
}

#[test]
fn native_task_capacity_never_evicts_a_live_result() {
    let (mut e, mut s) = open(true);
    let permit = e.prepare_analysis("propagate.track", args()["arguments"].clone()).unwrap();
    assert_eq!(request(&mut e, &mut s, "tools/call", args())["error"]["code"], -32001);
    let read = request(&mut e, &mut s, "tools/call", json!({"name":"scenario.info","arguments":{}}));
    assert_eq!(read["result"]["isError"], false);
    let blocked = request(&mut e, &mut s, "tools/call", json!({"name":"propagate.track","arguments":args()["arguments"]}));
    assert_eq!(blocked["result"]["structuredContent"]["class"], "analysis_busy");
    drop(permit);
    let mut keys = std::collections::BTreeSet::new();
    for _ in 1..MAX_TASKS {
        let task = submit(&mut e, &mut s, args());
        assert!(keys.insert(task["taskId"].as_str().unwrap().to_string()));
        assert_eq!(request(&mut e, &mut s, "tasks/result", task)["result"]["isError"], false);
    }
    let last = submit(&mut e, &mut s, args());
    assert!(!keys.contains(last["taskId"].as_str().unwrap()));
    // A full registry cannot publish the last task as a side effect of rejecting the next one.
    assert_eq!(request(&mut e, &mut s, "tools/call", args())["error"]["code"], -32001);
    assert_eq!(request(&mut e, &mut s, "tasks/cancel", last.clone())["result"]["status"], "cancelled");
    assert_eq!(request(&mut e, &mut s, "tasks/result", last)["result"]["structuredContent"]["class"], "analysis_cancelled");
    assert_eq!(request(&mut e, &mut s, "tools/call", args())["error"]["code"], -32001);
    for id in keys {
        assert_eq!(request(&mut e, &mut s, "tasks/get", json!({"taskId":id}))["result"]["status"], "completed");
    }
}
