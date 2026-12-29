use std::time::Duration;

use aether_data_contracts::repository::{
    usage::recap::{BlessingResult, RecapBlessing},
    users::StoredUserAuthRecord,
};
use axum::{
    body::Bytes,
    http::{HeaderValue, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    Json,
};
use serde::Deserialize;
use tokio::sync::broadcast::{error::RecvError, Receiver};

use super::{build_auth_error_response, AppState};

#[derive(Deserialize)]
struct Input {
    content: String,
    #[serde(default)]
    is_anonymous: bool,
}

fn parse_input(body: Option<&Bytes>) -> Result<Input, &'static str> {
    let input: Input = serde_json::from_slice(body.map_or(&[][..], Bytes::as_ref))
        .map_err(|_| "请输入祝福内容")?;
    let normalized = input.content.replace(
        |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'),
        " ",
    );
    let content = normalized.trim();
    if content.is_empty() {
        return Err("请输入祝福内容");
    }
    if content.chars().count() > 20 {
        return Err("祝福内容不能超过 20 个字");
    }
    Ok(Input {
        content: content.to_owned(),
        is_anonymous: input.is_anonymous,
    })
}

fn author_name(user: &StoredUserAuthRecord) -> &str {
    user.display_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&user.username)
}

pub(super) async fn handle(
    state: &AppState,
    user: &StoredUserAuthRecord,
    year: i16,
    kind: &str,
    body: Option<&Bytes>,
) -> Response {
    if kind == "recap_blessings_stream" {
        return stream(state.recap_blessings.subscribe(), year);
    }
    let unavailable =
        || build_auth_error_response(StatusCode::SERVICE_UNAVAILABLE, "祝福服务暂不可用", false);
    let Some(repository) = state.data.recap_blessings() else {
        return unavailable();
    };
    if kind == "recap_blessings" {
        return match repository.latest(year).await {
            Ok(items) => Json(serde_json::json!({ "items": items })).into_response(),
            Err(error) => {
                tracing::warn!(%error, year, "recap blessings read failed");
                unavailable()
            }
        };
    }

    let input = match parse_input(body) {
        Ok(input) => input,
        Err(detail) => return build_auth_error_response(StatusCode::BAD_REQUEST, detail, false),
    };
    let Ok(user_id) = user.id.parse() else {
        return unavailable();
    };
    match repository
        .create(
            year,
            user_id,
            author_name(user).to_owned(),
            input.is_anonymous,
            input.content,
        )
        .await
    {
        Ok(BlessingResult::Created(item)) => {
            let _ = state.recap_blessings.send(item.clone());
            (StatusCode::CREATED, Json(item)).into_response()
        }
        Ok(BlessingResult::TooFrequent) => build_auth_error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "发送太快啦，请稍等几秒再试",
            false,
        ),
        Ok(BlessingResult::YearlyLimit) => build_auth_error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "今年已送出 10 条满满祝福啦",
            false,
        ),
        Err(error) => {
            tracing::warn!(%error, year, "recap blessing write failed");
            unavailable()
        }
    }
}

fn stream(mut receiver: Receiver<RecapBlessing>, year: i16) -> Response {
    let events = async_stream::stream! {
        loop {
            match receiver.recv().await {
                Ok(item) if item.year == year => {
                    yield Event::default().event("blessing").id(&item.id).json_data(&item);
                }
                Ok(_) | Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            }
        }
    };
    let mut response = Sse::new(events)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(25)))
        .into_response();
    response
        .headers_mut()
        .insert("x-accel-buffering", HeaderValue::from_static("no"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annual_recap::tests::user;

    #[test]
    fn recap_blessing_normalizes_controls_and_counts_unicode_scalars() {
        let parse = |s: &str| {
            let body = Bytes::from(serde_json::json!({"content": s}).to_string());
            parse_input(Some(&body)).map(|input| input.content)
        };
        assert_eq!(parse(" \r新\n年\u{2028}好\t ").unwrap(), "新 年 好");
        assert_eq!(parse("\n \0\t"), Err("请输入祝福内容"));
        let twenty = "新\u{1f389}".repeat(10);
        assert_eq!(parse(&twenty).unwrap(), twenty);
        assert_eq!(parse(&(twenty + "字")), Err("祝福内容不能超过 20 个字"));
    }

    #[test]
    fn recap_blessing_name_uses_trimmed_display_name_or_username() {
        let mut actor = user("active", "user");
        assert_eq!(author_name(&actor), actor.username);
        actor.display_name = Some("  ".into());
        assert_eq!(author_name(&actor), actor.username);
        actor.display_name = Some("  同事  ".into());
        assert_eq!(author_name(&actor), "同事");
    }

    #[tokio::test]
    async fn recap_blessings_stream_recovers_from_lag_and_drops_subscription() {
        use futures_util::StreamExt;
        let (tx, rx) = tokio::sync::broadcast::channel(2);
        let mut body = stream(rx, 2026).into_body().into_data_stream();
        for (id, year) in [("lost", 2026), ("other", 2025), ("latest", 2026)] {
            tx.send(RecapBlessing::from_record(
                id.into(),
                year,
                "user".into(),
                "Alice".into(),
                false,
                "Hello".into(),
                chrono::Utc::now(),
            ))
            .unwrap();
        }
        let bytes = tokio::time::timeout(Duration::from_secs(1), body.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(std::str::from_utf8(&bytes)
            .unwrap()
            .contains("id: latest\n"));
        drop(body);
        assert_eq!(tx.receiver_count(), 0);
    }
}
