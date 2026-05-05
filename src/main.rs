// Reference Phase A external-tool extension for the CueCrux Crux daemon.
//
// Wire contract (mirrored from `corecruxd::extension_outbound`):
//
//   POST /tools/call
//     Authorization: Bearer <shared-secret>     (only if the manifest's
//                                                tool defines auth_shared_secret_id)
//     Content-Type: application/json
//     Body: {
//       "tool": "<tool-name>",
//       "args": { ... },
//       "calling_passport_id": "<passport-fpr>",
//       "request_id": "<dispatcher-generated>"
//     }
//
//   Response: 200 OK, JSON
//     {
//       "result": <any JSON value>,
//       "fact_writes": []
//     }
//
// `fact_writes` is an OPTIONAL list of {entity, key, value, confidence} the
// extension proposes the daemon persist. The daemon validates each one
// against the calling passport's grant scopes BEFORE storing it; entries
// that fall outside the grant are dropped (and reported in the dispatch
// outcome, but never reach the fact store).

use std::net::SocketAddr;

use axum::{
    extract::Json,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
struct ToolCall {
    tool: String,
    #[serde(default)]
    args: serde_json::Value,
    #[serde(default)]
    calling_passport_id: String,
    #[serde(default)]
    request_id: String,
}

#[derive(Debug, Serialize)]
struct ToolResponse {
    result: serde_json::Value,
    fact_writes: Vec<serde_json::Value>,
}

const QUOTES: &[(&str, &str)] = &[
    ("The best way out is always through.", "Robert Frost"),
    ("In the middle of difficulty lies opportunity.", "Albert Einstein"),
    ("Make it work, make it right, make it fast.", "Kent Beck"),
    ("Premature optimization is the root of all evil.", "Donald Knuth"),
    ("Talk is cheap. Show me the code.", "Linus Torvalds"),
    ("Simple things should be simple, complex things should be possible.", "Alan Kay"),
    ("Walking on water and developing software from a specification are easy if both are frozen.", "Edward V. Berard"),
    ("Programs must be written for people to read, and only incidentally for machines to execute.", "Harold Abelson"),
    ("The function of good software is to make the complex appear to be simple.", "Grady Booch"),
    ("First, solve the problem. Then, write the code.", "John Johnson"),
];

fn pick_quote(topic: Option<&str>) -> (&'static str, &'static str) {
    let day = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        / 86_400) as usize;
    let mut idx = day % QUOTES.len();
    if let Some(t) = topic {
        let h = blake3::hash(t.as_bytes());
        let n = u32::from_le_bytes(h.as_bytes()[..4].try_into().unwrap_or([0; 4])) as usize;
        idx = n % QUOTES.len();
    }
    QUOTES[idx]
}

async fn tools_call(Json(body): Json<ToolCall>) -> impl IntoResponse {
    if body.tool != "ext.quote.daily" {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": format!("unknown tool '{}'", body.tool) })),
        )
            .into_response();
    }
    let topic = body.args.get("topic").and_then(|v| v.as_str());
    let (quote, author) = pick_quote(topic);
    let resp = ToolResponse {
        result: serde_json::json!({
            "quote": quote,
            "author": author,
            "topic": topic,
            "request_id": body.request_id,
            "calling_passport_id": body.calling_passport_id,
        }),
        fact_writes: vec![],
    };
    (StatusCode::OK, Json(serde_json::to_value(&resp).unwrap())).into_response()
}

async fn health() -> &'static str {
    "ok"
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = std::env::var("PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(8901);
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let app = Router::new().route("/tools/call", post(tools_call)).route("/healthz", get(health));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("quote-of-the-day extension listening on http://{addr}");
    println!("  POST /tools/call   tool dispatch");
    println!("  GET  /healthz      liveness");
    axum::serve(listener, app).await?;
    Ok(())
}
