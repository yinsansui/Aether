//! OpenAI Responses WebSocket protocol entry point, session engine, and adapters.
//!
//! The route is protocol-oriented. `session` bootstraps the authenticated
//! connection, `connection` owns the socket FSM, `client` and `quota` own
//! protocol/retry policy, and `lifecycle`/`turn` bridge each turn into the
//! existing usage and audit runtime. Adapters contain only provider-specific
//! connection and metadata behavior.

mod adapter;
mod adapters;
mod admission;
mod binding;
mod client;
mod connection;
mod continuation;
mod control;
mod frame;
mod lifecycle;
mod observation;
mod ownership;
mod plan_admission;
mod quota;
mod redaction;
mod relay_policy;
mod request;
mod session;
mod settlement;
mod state;
mod turn;
mod turn_state;
mod upstream;

pub(crate) use admission::ResponsesWebSocketTurnAdmission;

use std::net::SocketAddr;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, Response, StatusCode, Uri};

use crate::ai_serving::ResponsesWebSocketDecision;
use crate::handlers::proxy::websocket::ingress::{
    prepare_authenticated_ai_websocket, AuthenticatedAiWebSocketUpgradePreparation,
    WebSocketIngressSpec,
};
use crate::handlers::proxy::websocket::session::RESPONSES_WEBSOCKET_SESSION_LIMITS;
use crate::{AppState, GatewayError};

pub(crate) async fn responses_websocket(
    State(state): State<AppState>,
    ConnectInfo(remote_addr): ConnectInfo<SocketAddr>,
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    uri: Uri,
) -> Result<Response<Body>, GatewayError> {
    let prepared = match prepare_authenticated_ai_websocket(
        state,
        remote_addr,
        headers,
        uri,
        RESPONSES_WEBSOCKET_INGRESS_SPEC,
    )
    .await?
    {
        AuthenticatedAiWebSocketUpgradePreparation::Ready(prepared) => prepared,
        AuthenticatedAiWebSocketUpgradePreparation::Rejected(response) => return Ok(response),
    };
    let context = prepared.context();
    if let Some(model) = codex_turn_model(&context.headers) {
        let parts = request::build_planning_parts(context);
        let check = ResponsesWebSocketDecision::only_http_providers(
            prepared.state(),
            &parts,
            &context.trace_id,
            &context.decision,
            &model,
        );
        // The hint may only decline an upgrade. A slow or inconclusive lookup
        // must leave the actual response.create in charge of routing.
        match tokio::time::timeout(Duration::from_millis(200), check).await {
            Ok(Ok(true)) => {
                return prepared.rejection_response(
                    StatusCode::UPGRADE_REQUIRED,
                    "WebSocket is unavailable for this model. Use HTTP streaming.",
                );
            }
            Ok(Ok(false)) => {}
            Ok(Err(error)) => tracing::debug!(
                trace_id = %context.trace_id,
                model = ?model,
                error = ?error,
                "Responses WebSocket preflight failed, continuing with upgrade"
            ),
            Err(_) => tracing::debug!(
                trace_id = %context.trace_id, model = ?model,
                "Responses WebSocket preflight timed out, continuing with upgrade"
            ),
        }
    }
    Ok(prepared.into_response(
        ws,
        RESPONSES_WEBSOCKET_SESSION_LIMITS,
        session::run_responses_websocket,
    ))
}

fn codex_turn_model(headers: &HeaderMap) -> Option<String> {
    let mut values = headers.get_all("x-codex-turn-metadata").iter();
    let value = values.next()?;
    if values.next().is_some() {
        return None;
    }
    let metadata: serde_json::Value = serde_json::from_slice(value.as_bytes()).ok()?;
    // A 426 sticks to the thread. Prewarm can name a different model from
    // the first turn, so wait for a real turn handshake before opting out.
    if metadata.get("request_kind")?.as_str()? != "turn" {
        return None;
    }
    request::validated_response_create_model(metadata.get("model")?)
        .ok()
        .map(str::to_owned)
}

const RESPONSES_WEBSOCKET_INGRESS_SPEC: WebSocketIngressSpec = WebSocketIngressSpec {
    route_unavailable_message: "WebSocket route is unavailable",
};
