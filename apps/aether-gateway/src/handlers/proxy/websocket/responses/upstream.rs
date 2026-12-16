//! Physical upstream WebSocket binding and transport helpers.

use std::collections::BTreeMap;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message as AxumWsMessage};
use bytes::Bytes;
use futures_util::{Sink, SinkExt, StreamExt, TryFutureExt};
use http::{header, StatusCode, Version};
use serde_json::Value;
use tokio_tungstenite::tungstenite::{
    handshake::{client::generate_key, derive_accept_key},
    protocol::{
        frame::{
            coding::{Data, OpCode},
            Frame,
        },
        Role, WebSocketConfig,
    },
    Message,
};
use tokio_tungstenite::WebSocketStream;

use super::adapter::ResponsesWebSocketProtocolAdapter;
use super::binding::{UpstreamBindingIdentity, UpstreamBindingIdentityError};
use super::plan_admission::responses_websocket_plan_permit_is_healthy;
use super::redaction::ResponsesWebSocketRedactionRestorer;
use super::request::{planned_request_uses_codex_responses_lite, planned_response_create_event};
use super::state::{
    BoundResponsesConnection, ContinuationResponseIds, ExhaustedResponsesWebSocketExclusions,
};
use super::turn::UpstreamRequestState;
use super::turn_state::ResponsesTurnState;
use crate::ai_serving::{AiExecutionDecision, ResponsesWebSocketBodyNormalization};
use crate::handlers::proxy::websocket::session::{
    RELAY_WRITE_TIMEOUT, RESPONSES_WEBSOCKET_SESSION_LIMITS,
};
use crate::handlers::proxy::websocket::transport::{
    bounded_send, prepare_websocket_handshake, send_teardown_message, websocket_response_headers,
    UpstreamWebSocketErrorCodes, WebSocketWriteError,
};

pub(super) type ResponsesUpstream = WebSocketStream<wreq::Upgraded>;
const UPSTREAM_FRAME_BYTES: usize = 8 << 20;

fn valid_websocket_accept(headers: &http::HeaderMap, key: &str) -> bool {
    let mut values = headers.get_all(header::SEC_WEBSOCKET_ACCEPT).iter();
    matches!((values.next(), values.next()), (Some(value), None)
        if value.as_bytes() == derive_accept_key(key.as_bytes()).as_bytes())
}

// wreq's typed WebSocket hides raw frames. Keep its HTTP/1.1 transport and
// upgrade the validated connection into the same client-side tungstenite codec.
async fn connect_responses_upstream(
    decision: &AiExecutionDecision,
    errors: UpstreamWebSocketErrorCodes,
) -> Result<(ResponsesUpstream, BTreeMap<String, String>), &'static str> {
    let (client, mut url, headers) = prepare_websocket_handshake(decision, errors)?;
    let scheme = if url.scheme() == "wss" {
        "https"
    } else {
        "http"
    };
    url.set_scheme(scheme)
        .map_err(|_| errors.upstream_url_invalid)?;
    let key = generate_key();
    let response = client
        .get(url.as_str())
        .version(Version::HTTP_11)
        .headers(headers)
        .header(header::CONNECTION, "upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, key.as_str())
        .send()
        .await
        .map_err(|_| errors.handshake_failed)?;
    if response.status() != StatusCode::SWITCHING_PROTOCOLS {
        return Err(errors.upgrade_rejected);
    }
    let headers = response.headers();
    let connection_upgrade = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|token| token.trim().eq_ignore_ascii_case("upgrade"));
    if response.version() != Version::HTTP_11
        || !connection_upgrade
        || !headers
            .get(header::UPGRADE)
            .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"websocket"))
        || !valid_websocket_accept(headers, &key)
        || headers.contains_key(header::SEC_WEBSOCKET_PROTOCOL)
        || headers.contains_key(header::SEC_WEBSOCKET_EXTENSIONS)
    {
        return Err(errors.upgrade_failed);
    }
    let response_headers = websocket_response_headers(headers);
    let upgraded = response
        .upgrade()
        .await
        .map_err(|_| errors.upgrade_failed)?;
    let limits = RESPONSES_WEBSOCKET_SESSION_LIMITS;
    let config = WebSocketConfig::default()
        .max_frame_size(Some(limits.max_frame_size))
        .max_message_size(Some(limits.max_message_size));
    let socket = WebSocketStream::from_raw_socket(upgraded, Role::Client, Some(config)).await;
    Ok((socket, response_headers))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResponsesWebSocketUpstreamSendError {
    PlanUsagePermitLost,
    Transport(WebSocketWriteError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResponsesWebSocketUpstreamBindError {
    PlanUsagePermitLost,
    Transport(&'static str),
}

/// 上游 WebSocket 握手的默认绝对 deadline（30 秒）。
/// 覆盖 DNS → TCP connect → TLS → HTTP 101 Upgrade → 发送首条 event 的完整链路。
/// 如果 decision 配置了更短的 first_byte_ms 或 total_ms，取其与此值的较小者。
const DEFAULT_UPSTREAM_HANDSHAKE_DEADLINE_MS: u64 = 30_000;

/// 从 decision.timeouts 推导实际 handshake 绝对 deadline。
/// 取 first_byte_ms / total_ms / DEFAULT 三者中的最小正值。
pub(super) fn resolve_upstream_handshake_deadline(decision: &AiExecutionDecision) -> Duration {
    let mut deadline_ms = DEFAULT_UPSTREAM_HANDSHAKE_DEADLINE_MS;
    if let Some(timeouts) = decision.timeouts.as_ref() {
        if let Some(first_byte_ms) = timeouts.first_byte_ms.filter(|v| *v > 0) {
            deadline_ms = deadline_ms.min(first_byte_ms);
        }
        if let Some(total_ms) = timeouts.total_ms.filter(|v| *v > 0) {
            deadline_ms = deadline_ms.min(total_ms);
        }
    }
    Duration::from_millis(deadline_ms)
}

pub(super) async fn bind_responses_upstream<F>(
    decision: &AiExecutionDecision,
    normalization: ResponsesWebSocketBodyNormalization,
    initial_event: &Value,
    adapter: &'static dyn ResponsesWebSocketProtocolAdapter,
    plan_usage_permit: Option<&aether_runtime::AdmissionPermit>,
    record_upstream_request_state: F,
) -> Result<BoundResponsesConnection, ResponsesWebSocketUpstreamBindError>
where
    F: FnMut(UpstreamRequestState),
{
    // 绝对 deadline：从此刻起必须在限定时间内完成握手 + 首条事件发送，
    // 防止慢 TLS / 慢 HTTP Upgrade 无限占用 connection permit。
    let handshake_deadline = resolve_upstream_handshake_deadline(decision);
    tokio::time::timeout(
        handshake_deadline,
        bind_responses_upstream_inner(
            decision,
            normalization,
            initial_event,
            adapter,
            plan_usage_permit,
            record_upstream_request_state,
        ),
    )
    .await
    .map_err(|_| {
        ResponsesWebSocketUpstreamBindError::Transport(
            "responses_websocket_upstream_handshake_timeout",
        )
    })?
}

/// 实际执行握手 + 首条事件发送的内部函数，由外层 timeout 包裹。
async fn bind_responses_upstream_inner<F>(
    decision: &AiExecutionDecision,
    normalization: ResponsesWebSocketBodyNormalization,
    initial_event: &Value,
    adapter: &'static dyn ResponsesWebSocketProtocolAdapter,
    plan_usage_permit: Option<&aether_runtime::AdmissionPermit>,
    record_upstream_request_state: F,
) -> Result<BoundResponsesConnection, ResponsesWebSocketUpstreamBindError>
where
    F: FnMut(UpstreamRequestState),
{
    let binding_identity =
        UpstreamBindingIdentity::from_decision(adapter, decision).map_err(|error| {
            ResponsesWebSocketUpstreamBindError::Transport(match error {
                UpstreamBindingIdentityError::MissingUpstreamUrl => {
                    adapter.upstream_errors().upstream_url_missing
                }
                UpstreamBindingIdentityError::InvalidUpstreamUrl => {
                    adapter.upstream_errors().upstream_url_invalid
                }
                UpstreamBindingIdentityError::InvalidHandshakeHeaders => {
                    adapter.upstream_errors().headers_invalid
                }
            })
        })?;
    let (mut upstream, upstream_response_headers) =
        connect_responses_upstream(decision, adapter.upstream_errors())
            .await
            .map_err(ResponsesWebSocketUpstreamBindError::Transport)?;
    let first_event = planned_response_create_event(decision, &normalization, initial_event)
        .map_err(ResponsesWebSocketUpstreamBindError::Transport)?;
    send_responses_websocket_upstream_message(
        &mut upstream,
        first_event,
        plan_usage_permit,
        record_upstream_request_state,
    )
    .await
    .map_err(|error| match error {
        ResponsesWebSocketUpstreamSendError::PlanUsagePermitLost => {
            ResponsesWebSocketUpstreamBindError::PlanUsagePermitLost
        }
        ResponsesWebSocketUpstreamSendError::Transport(_) => {
            ResponsesWebSocketUpstreamBindError::Transport(
                "responses_websocket_initial_send_failed",
            )
        }
    })?;

    let client_model = initial_event
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ResponsesWebSocketUpstreamBindError::Transport(
            "responses_websocket_model_missing",
        ))?
        .to_string();
    let provider_model = decision
        .provider_request_body
        .as_ref()
        .and_then(|body| body.get("model"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            decision
                .mapped_model
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
        .ok_or(ResponsesWebSocketUpstreamBindError::Transport(
            "responses_websocket_mapped_model_missing",
        ))?
        .to_string();

    let responses_lite_static_config =
        planned_request_uses_codex_responses_lite(decision, &normalization).then(|| {
            super::request::ResponsesLiteStaticConfig::from_response_create(initial_event)
        });

    Ok(BoundResponsesConnection {
        upstream: Some(upstream),
        adapter,
        client_model,
        provider_model,
        decision_template: decision.clone(),
        body_normalization: normalization,
        responses_lite_static_config,
        binding_identity,
        continuation_response_ids: ContinuationResponseIds::default(),
        // 首条 response.create 已经发出，但这一轮的 logical turn 和 attempt 由调用方
        // 通过 `ResponsesTurnState::begin` 装上：绑定本身不持有记账状态。
        turn_state: ResponsesTurnState::Idle,
        // 同理，这一轮的 mask session 也由调用方登记：绑定看不到脱敏链路。
        redaction_restorer: ResponsesWebSocketRedactionRestorer::default(),
        next_turn_index: 2,
        upstream_response_headers,
        pending_adapter_drain: None,
        pending_adapter_observation: None,
        exhausted_exclusions: ExhaustedResponsesWebSocketExclusions::default(),
        pending_turn_finalization: None,
    })
}

pub(super) async fn send_responses_websocket_upstream_message<F>(
    upstream: &mut (impl Sink<Message> + Unpin),
    message: String,
    plan_usage_permit: Option<&aether_runtime::AdmissionPermit>,
    mut record_upstream_request_state: F,
) -> Result<(), ResponsesWebSocketUpstreamSendError>
where
    F: FnMut(UpstreamRequestState),
{
    if !responses_websocket_plan_permit_is_healthy(plan_usage_permit) {
        return Err(ResponsesWebSocketUpstreamSendError::PlanUsagePermitLost);
    }
    let mut frames = upstream_text_frames(message);
    let first = frames
        .next()
        .expect("a text message has at least one frame");
    let fragmented = matches!(&first, Message::Frame(frame) if !frame.header().is_final);
    bounded_send(RELAY_WRITE_TIMEOUT, upstream.feed(first).map_err(|_| ()))
        .await
        .map_err(ResponsesWebSocketUpstreamSendError::Transport)?;
    if fragmented {
        record_upstream_request_state(UpstreamRequestState::Fragmenting);
    } else {
        record_upstream_request_state(UpstreamRequestState::PossiblySent);
    }
    bounded_send(RELAY_WRITE_TIMEOUT, async {
        for frame in frames {
            upstream.feed(frame).await.map_err(|_| ())?;
        }
        // No await between accepting FIN and recording the irreversible handoff.
        if fragmented {
            record_upstream_request_state(UpstreamRequestState::PossiblySent);
        }
        upstream.flush().await.map_err(|_| ())
    })
    .await
    .map_err(ResponsesWebSocketUpstreamSendError::Transport)?;
    record_upstream_request_state(UpstreamRequestState::Sent);
    Ok(())
}

fn upstream_text_frames(text: String) -> impl Iterator<Item = Message> {
    let text = tokio_tungstenite::tungstenite::Utf8Bytes::from(text);
    let bytes: Bytes = text.clone().into();
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let start = next.take()?;
        if text.len() <= UPSTREAM_FRAME_BYTES {
            return Some(Message::Text(text.clone()));
        }
        let end = text.floor_char_boundary(start + UPSTREAM_FRAME_BYTES);
        let opcode = if start == 0 {
            Data::Text
        } else {
            Data::Continue
        };
        let frame = Frame::message(
            bytes.slice(start..end),
            OpCode::Data(opcode),
            end == text.len(),
        );
        next = (end < text.len()).then_some(end);
        Some(Message::Frame(frame))
    })
}

pub(super) async fn receive_optional_upstream(
    upstream: &mut Option<ResponsesUpstream>,
) -> Option<Result<AxumWsMessage, ()>> {
    let Some(upstream) = upstream else {
        return std::future::pending().await;
    };
    let Ok(message) = upstream.next().await? else {
        return Some(Err(()));
    };
    Some(Ok(match message {
        Message::Text(text) => AxumWsMessage::Text(text.to_string().into()),
        Message::Binary(data) => AxumWsMessage::Binary(data),
        Message::Ping(data) => AxumWsMessage::Ping(data),
        Message::Pong(data) => AxumWsMessage::Pong(data),
        Message::Close(frame) => AxumWsMessage::Close(frame.map(|frame| CloseFrame {
            code: frame.code.into(),
            reason: frame.reason.to_string().into(),
        })),
        Message::Frame(_) => return Some(Err(())),
    }))
}

pub(super) async fn close_responses_upstream(upstream: &mut ResponsesUpstream) {
    send_teardown_message(upstream.close(None).map_err(|_| ())).await;
}

pub(super) async fn close_bound_upstream(bound: &mut BoundResponsesConnection) {
    if let Some(mut upstream) = bound.upstream.take() {
        close_responses_upstream(&mut upstream).await;
    }
}

pub(super) fn decision_reuses_bound_upstream(
    bound: &BoundResponsesConnection,
    adapter: &'static dyn ResponsesWebSocketProtocolAdapter,
    decision: &AiExecutionDecision,
) -> bool {
    bound.upstream.is_some()
        && UpstreamBindingIdentity::from_decision(adapter, decision)
            .map(|identity| bound.binding_identity == identity)
            .unwrap_or(false)
}

pub(super) fn decision_bound_upstream_change_fields(
    bound: &BoundResponsesConnection,
    adapter: &'static dyn ResponsesWebSocketProtocolAdapter,
    decision: &AiExecutionDecision,
) -> Vec<String> {
    if bound.upstream.is_none() {
        return vec!["upstream_socket".to_string()];
    }
    match UpstreamBindingIdentity::from_decision(adapter, decision) {
        Ok(identity) => bound.binding_identity.changed_field_names(&identity),
        Err(_) => vec!["binding_identity_invalid".to_string()],
    }
}

#[cfg(test)]
mod tests {
    use std::future::ready;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use aether_contracts::ExecutionTimeouts;
    use futures_util::sink;

    use crate::ai_serving::AiExecutionDecision;

    use super::{
        resolve_upstream_handshake_deadline, send_responses_websocket_upstream_message,
        ResponsesWebSocketUpstreamBindError, ResponsesWebSocketUpstreamSendError,
        UpstreamRequestState, WebSocketWriteError, DEFAULT_UPSTREAM_HANDSHAKE_DEADLINE_MS,
        UPSTREAM_FRAME_BYTES,
    };

    #[test]
    fn duplicate_websocket_accept_is_rejected_even_when_both_values_match() {
        use http::{header::SEC_WEBSOCKET_ACCEPT, HeaderMap, HeaderValue};

        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let accept = HeaderValue::from_static("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        let mut headers = HeaderMap::new();
        headers.append(SEC_WEBSOCKET_ACCEPT, accept.clone());
        assert!(super::valid_websocket_accept(&headers, key));
        headers.append(SEC_WEBSOCKET_ACCEPT, accept);
        assert!(!super::valid_websocket_accept(&headers, key));
    }

    #[test]
    fn text_fragments_preserve_utf8_at_the_frame_limit() {
        use super::{upstream_text_frames, Message};

        let mut input = "a".repeat(UPSTREAM_FRAME_BYTES);
        let mut single = upstream_text_frames(input.clone());
        assert!(matches!(single.next(), Some(Message::Text(_))));
        assert!(single.next().is_none());

        input.pop();
        input.push_str("中文");
        let mut reassembled = String::new();
        for frame in upstream_text_frames(input.clone()) {
            let Message::Frame(frame) = frame else {
                panic!("expected fragmented text");
            };
            assert!(frame.payload().len() <= UPSTREAM_FRAME_BYTES);
            reassembled.push_str(std::str::from_utf8(frame.payload()).unwrap());
        }
        assert!(reassembled == input);
    }

    struct MutablePermitHealth(Arc<AtomicBool>);

    impl aether_runtime::AdmissionPermitHealth for MutablePermitHealth {
        fn is_healthy(&self) -> bool {
            self.0.load(Ordering::Acquire)
        }
    }

    #[tokio::test]
    async fn unhealthy_plan_permit_rejects_before_polling_the_upstream_send() {
        let permit = aether_runtime::AdmissionPermit::from_parts(
            None,
            Some(MutablePermitHealth(Arc::new(AtomicBool::new(false)))),
        )
        .expect("test permit");
        let mut writer = sink::unfold((), |(), _| -> std::future::Ready<Result<(), ()>> {
            panic!("no frame should be queued")
        });
        let result = send_responses_websocket_upstream_message(
            &mut writer,
            "hello".into(),
            Some(&permit),
            |_| panic!("unexpected handoff"),
        )
        .await;
        assert_eq!(
            result,
            Err(ResponsesWebSocketUpstreamSendError::PlanUsagePermitLost)
        );
    }

    #[tokio::test]
    async fn single_frame_handoff_survives_permit_loss_during_flush() {
        let healthy = Arc::new(AtomicBool::new(true));
        let permit = aether_runtime::AdmissionPermit::from_parts(
            None,
            Some(MutablePermitHealth(healthy.clone())),
        )
        .expect("test permit");
        let mut states = Vec::new();
        let mut writer = sink::unfold((), |(), _| ready(Ok::<_, ()>(())));
        send_responses_websocket_upstream_message(
            &mut writer,
            "hello".into(),
            Some(&permit),
            |state| {
                states.push(state);
                healthy.store(false, Ordering::Release);
            },
        )
        .await
        .unwrap();
        assert_eq!(
            states,
            [
                UpstreamRequestState::PossiblySent,
                UpstreamRequestState::Sent
            ]
        );
    }

    #[tokio::test]
    async fn only_queued_fin_can_defer_a_failed_request_reservation() {
        use UpstreamRequestState::{Fragmenting, PossiblySent};

        // unfold resolves each write on the next poll_ready, or on flush for FIN.
        for (fail_at, expected) in [
            (1, vec![Fragmenting]),
            (2, vec![Fragmenting]),
            (3, vec![Fragmenting, PossiblySent]),
        ] {
            let mut writer = sink::unfold(1, |index, _| {
                ready(if index == fail_at {
                    Err(())
                } else {
                    Ok(index + 1)
                })
            });
            let mut states = Vec::new();
            let result = send_responses_websocket_upstream_message(
                &mut writer,
                "a".repeat(2 * UPSTREAM_FRAME_BYTES + 1),
                None,
                |state| states.push(state),
            )
            .await;
            assert_eq!(
                result,
                Err(ResponsesWebSocketUpstreamSendError::Transport(
                    WebSocketWriteError::Failed
                ))
            );
            assert_eq!(states, expected);
            assert_eq!(
                states.last().unwrap().may_have_reached_provider(),
                fail_at == 3
            );
        }
    }

    #[tokio::test]
    async fn cancellation_during_flush_keeps_the_handoff_recorded() {
        let mut states = Vec::new();
        let mut writer = sink::unfold((), |(), _| std::future::pending::<Result<(), ()>>());
        {
            let send = send_responses_websocket_upstream_message(
                &mut writer,
                "hello".into(),
                None,
                |state| states.push(state),
            );
            assert!(futures_util::poll!(std::pin::pin!(send)).is_pending());
        }
        assert_eq!(states, [UpstreamRequestState::PossiblySent]);
    }

    fn sample_decision() -> AiExecutionDecision {
        AiExecutionDecision {
            action: "local".to_string(),
            decision_kind: None,
            execution_strategy: None,
            conversion_mode: None,
            request_id: None,
            candidate_id: None,
            provider_name: None,
            provider_type: Some("custom".to_string()),
            provider_id: None,
            endpoint_id: None,
            key_id: None,
            upstream_base_url: None,
            upstream_url: Some("https://example.test/v1/responses".to_string()),
            provider_request_method: None,
            auth_header: None,
            auth_value: None,
            provider_api_format: Some("openai:responses".to_string()),
            client_api_format: Some("openai:responses".to_string()),
            provider_contract: None,
            client_contract: None,
            model_name: None,
            mapped_model: Some("provider-model".to_string()),
            prompt_cache_key: None,
            extra_headers: std::collections::BTreeMap::new(),
            provider_request_headers: std::collections::BTreeMap::new(),
            provider_request_body: None,
            provider_request_body_base64: None,
            content_type: None,
            content_encoding: None,
            request_gzip: None,
            proxy: None,
            transport_profile: None,
            timeouts: None,
            upstream_is_stream: true,
            report_kind: None,
            report_context: None,
            auth_context: None,
        }
    }

    #[test]
    fn handshake_deadline_defaults_to_30s_without_configured_timeouts() {
        let decision = sample_decision();
        let deadline = resolve_upstream_handshake_deadline(&decision);
        assert_eq!(
            deadline,
            Duration::from_millis(DEFAULT_UPSTREAM_HANDSHAKE_DEADLINE_MS)
        );
    }

    #[test]
    fn handshake_deadline_uses_first_byte_ms_when_shorter_than_default() {
        let mut decision = sample_decision();
        decision.timeouts = Some(ExecutionTimeouts {
            first_byte_ms: Some(10_000),
            total_ms: Some(60_000),
            ..ExecutionTimeouts::default()
        });
        let deadline = resolve_upstream_handshake_deadline(&decision);
        assert_eq!(deadline, Duration::from_millis(10_000));
    }

    #[test]
    fn handshake_deadline_uses_total_ms_when_shorter_than_first_byte_and_default() {
        let mut decision = sample_decision();
        decision.timeouts = Some(ExecutionTimeouts {
            first_byte_ms: Some(25_000),
            total_ms: Some(8_000),
            ..ExecutionTimeouts::default()
        });
        let deadline = resolve_upstream_handshake_deadline(&decision);
        assert_eq!(deadline, Duration::from_millis(8_000));
    }

    #[test]
    fn handshake_deadline_ignores_zero_values() {
        let mut decision = sample_decision();
        decision.timeouts = Some(ExecutionTimeouts {
            first_byte_ms: Some(0),
            total_ms: Some(0),
            ..ExecutionTimeouts::default()
        });
        let deadline = resolve_upstream_handshake_deadline(&decision);
        assert_eq!(
            deadline,
            Duration::from_millis(DEFAULT_UPSTREAM_HANDSHAKE_DEADLINE_MS)
        );
    }

    #[test]
    fn handshake_deadline_does_not_exceed_default_even_with_larger_configured_values() {
        let mut decision = sample_decision();
        decision.timeouts = Some(ExecutionTimeouts {
            first_byte_ms: Some(120_000),
            total_ms: Some(600_000),
            ..ExecutionTimeouts::default()
        });
        let deadline = resolve_upstream_handshake_deadline(&decision);
        assert_eq!(
            deadline,
            Duration::from_millis(DEFAULT_UPSTREAM_HANDSHAKE_DEADLINE_MS)
        );
    }

    #[tokio::test]
    async fn bind_responses_upstream_times_out_against_stalled_server() {
        use super::bind_responses_upstream;
        use crate::ai_serving::ResponsesWebSocketBodyNormalization;
        use crate::handlers::proxy::websocket::responses::adapter::resolve_responses_websocket_adapter;
        use serde_json::json;

        // 启动一个接受 TCP 连接但永不完成 HTTP Upgrade 的 mock 服务器
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("mock listener should bind");
        let addr = listener.local_addr().expect("should have local addr");
        let _server = tokio::spawn(async move {
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                // 接受连接但不发送任何 HTTP 响应，模拟 stalled handshake
                tokio::spawn(async move {
                    let _hold = socket;
                    tokio::time::sleep(Duration::from_secs(300)).await;
                });
            }
        });

        let mut decision = sample_decision();
        decision.upstream_url = Some(format!("http://{addr}/v1/responses"));
        // 设置极短的 deadline 以便测试快速完成
        decision.timeouts = Some(ExecutionTimeouts {
            first_byte_ms: Some(100),
            total_ms: Some(200),
            ..ExecutionTimeouts::default()
        });
        decision.provider_request_body = Some(json!({"model": "test-model"}));

        let adapter = resolve_responses_websocket_adapter(
            crate::orchestration::ResponsesWebSocketAdapter::Standard,
        );
        let result = bind_responses_upstream(
            &decision,
            ResponsesWebSocketBodyNormalization::for_tests("test-model"),
            &json!({"type": "response.create", "model": "test-model"}),
            adapter,
            None,
            |_| {},
        )
        .await;

        assert_eq!(
            result.err().expect("bind should fail with timeout"),
            ResponsesWebSocketUpstreamBindError::Transport(
                "responses_websocket_upstream_handshake_timeout"
            )
        );
    }
}
