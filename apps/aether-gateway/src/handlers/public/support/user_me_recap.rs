use aether_data_contracts::repository::{usage::recap::RecapReader, users::StoredUserAuthRecord};
use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};

use super::{
    build_auth_error_response, resolve_authenticated_local_user, AppState,
    GatewayPublicRequestContext,
};
use crate::{annual_recap::RecapCache, data::GatewayDataState, roles::is_full_admin_role};

fn parse_year(path: &str) -> Option<i32> {
    let year = path
        .trim_end_matches('/')
        .strip_prefix("/api/users/me/recap/")?;
    if year.len() != 4 {
        return None;
    }
    year.parse().ok().filter(|y| (2024..=2030).contains(y))
}

#[path = "user_me_recap_blessings.rs"]
mod blessings;

pub(super) async fn handle(
    state: &AppState,
    context: &GatewayPublicRequestContext,
    headers: &HeaderMap,
    kind: &str,
    request_body: Option<&axum::body::Bytes>,
) -> Response {
    let auth = match resolve_authenticated_local_user(state, context, headers).await {
        Ok(auth) => auth,
        Err(response) => return response,
    };
    let path = context.request_path.trim_end_matches('/');
    let recap_path = match kind {
        "recap_blessings_stream" => path.strip_suffix("/blessings/stream"),
        "recap_blessings" | "recap_blessing_create" => path.strip_suffix("/blessings"),
        _ => Some(path),
    };
    let Some(year) = recap_path.and_then(parse_year) else {
        return build_auth_error_response(
            StatusCode::BAD_REQUEST,
            "年份应在 2024 至 2030 之间",
            false,
        );
    };
    if kind != "recap" {
        return blessings::handle(state, &auth.user, year as i16, kind, request_body).await;
    }
    authenticated_recap(
        &state.data,
        &state.recap_cache,
        state.data.recap_reader(),
        auth.user,
        year,
        context.request_query_string.as_deref().unwrap_or_default(),
    )
    .await
}

async fn authenticated_recap(
    data: &GatewayDataState,
    cache: &RecapCache,
    reader: Option<&dyn RecapReader>,
    actor: StoredUserAuthRecord,
    year: i32,
    query: &str,
) -> Response {
    let bad_query =
        || build_auth_error_response(StatusCode::BAD_REQUEST, "年度回顾查询参数无效或冲突", false);
    let (mut user_id, mut username) = (None, None);
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        let field = match key.as_ref() {
            "user_id" => &mut user_id,
            "username" => &mut username,
            _ => return bad_query(),
        };
        let value = value.trim();
        if !value.is_empty() && field.replace(value.to_owned()).is_some() {
            return bad_query();
        }
    }
    let matches_user = |user: &StoredUserAuthRecord| {
        user_id.as_deref().is_none_or(|id| id == user.id)
            && username.as_deref().is_none_or(|name| name == user.username)
    };
    let target = if matches_user(&actor) {
        actor
    } else {
        if !is_full_admin_role(&actor.role) {
            return build_auth_error_response(
                StatusCode::FORBIDDEN,
                "无权查看他人的年度回顾",
                false,
            );
        }
        let result = match (user_id.as_deref(), username.as_deref()) {
            (Some(id), _) => data.find_user_auth_by_id(id).await,
            (None, Some(name)) => data.find_user_auth_by_username(name).await,
            (None, None) => return bad_query(),
        };
        let target = match result {
            Ok(Some(user)) if !user.is_deleted => user,
            Ok(_) if user_id.is_some() && username.is_some() => return bad_query(),
            Ok(_) => return build_auth_error_response(StatusCode::NOT_FOUND, "用户不存在", false),
            Err(error) => {
                tracing::warn!(%error, year, "annual recap user lookup failed");
                return build_auth_error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "年度回顾暂不可用",
                    false,
                );
            }
        };
        if !matches_user(&target) {
            return bad_query();
        }
        tracing::info!(
            actor_user_id = %actor.id,
            target_user_id = %target.id,
            target_username = %target.username,
            year,
            "annual recap preview"
        );
        target
    };
    if let Some(reader) = reader {
        match cache.response(reader, year, &target).await {
            Ok(response) => return response,
            Err(error) => tracing::warn!(%error,year,"annual recap read failed"),
        }
    }
    build_auth_error_response(StatusCode::SERVICE_UNAVAILABLE, "年度回顾暂不可用", false)
}

#[test]
fn recap_year_is_a_single_bounded_segment() {
    for year in ["2023", "2031", "202a", "02026", "+2026", "2026/a"] {
        assert_eq!(parse_year(&format!("/api/users/me/recap/{year}")), None);
    }
    for year in [2024, 2026, 2030] {
        assert_eq!(
            parse_year(&format!("/api/users/me/recap/{year}")),
            Some(year)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annual_recap::tests::{user, Reader};
    use aether_data::repository::users::InMemoryUserReadRepository;
    use serde_json::{json, Value};
    use std::sync::Arc;

    fn data() -> GatewayDataState {
        let mut colleague = user("empty", "user");
        colleague.username = "changzhenhao".into();
        colleague.display_name = Some("Chang".into());
        GatewayDataState::with_user_reader_for_tests(Arc::new(
            InMemoryUserReadRepository::seed_auth_users(vec![colleague]),
        ))
    }

    async fn request(
        data: &GatewayDataState,
        cache: &RecapCache,
        role: &str,
        query: &str,
    ) -> Response {
        let actor = user("active", role);
        authenticated_recap(data, cache, Some(&Reader), actor, 2026, query).await
    }

    #[tokio::test]
    async fn recap_allows_non_admins_to_request_their_own_data() {
        let data = data();
        let cache = RecapCache::default();
        for role in ["user", "audit_admin"] {
            for query in [
                "",
                "username=+user+",
                "user_id=active",
                "user_id=active&username=user",
            ] {
                let response = request(&data, &cache, role, query).await;
                assert_eq!(response.status(), StatusCode::OK, "{role} {query}");
            }
        }
    }

    #[tokio::test]
    async fn recap_denies_cross_user_queries_before_disclosing_existence() {
        let data = data();
        let cache = RecapCache::default();
        for role in ["user", "audit_admin"] {
            for query in [
                "user_id=empty",
                "username=changzhenhao",
                "username=missing",
                "user_id=missing",
            ] {
                let response = request(&data, &cache, role, query).await;
                assert_eq!(response.status(), StatusCode::FORBIDDEN, "{role} {query}");
            }
        }
    }

    #[tokio::test]
    async fn recap_admin_checks_both_identifiers_and_rejects_ambiguous_queries() {
        let data = data();
        let cache = RecapCache::default();
        for (query, status) in [
            ("username=missing", StatusCode::NOT_FOUND),
            ("user_id=missing", StatusCode::NOT_FOUND),
            ("user_id=empty&username=user", StatusCode::BAD_REQUEST),
            (
                "user_id=active&username=changzhenhao",
                StatusCode::BAD_REQUEST,
            ),
            (
                "username=user&username=changzhenhao",
                StatusCode::BAD_REQUEST,
            ),
            ("unknown=value", StatusCode::BAD_REQUEST),
        ] {
            let response = request(&data, &cache, "admin", query).await;
            assert_eq!(response.status(), status, "{query}");
        }
    }

    #[tokio::test]
    async fn recap_admin_preview_uses_target_identity_data_and_permissions() {
        let data = data();
        let cache = RecapCache::default();
        for (query, own) in [
            ("username=user", true),
            ("username=changzhenhao", false),
            ("user_id=empty", false),
            ("user_id=%20empty+&username=+changzhenhao%20", false),
            ("username=+&user_id=%20", true),
            ("user_id=active&username=user", true),
            ("", true),
        ] {
            let response = request(&data, &cache, "admin", query).await;
            assert_eq!(response.status(), StatusCode::OK, "{query}");
            let bytes = axum::body::to_bytes(response.into_body(), 65536)
                .await
                .unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["has_data"], own, "{query}");
            if own {
                assert_eq!(body["identity"]["user_id"], "active");
                assert_eq!(body["identity"]["is_admin"], true);
                assert_eq!(body["admin_only"]["fallback_count"], 2);
            } else {
                assert_eq!(
                    body["identity"],
                    json!({
                        "user_id": "empty", "username": "changzhenhao",
                        "display_name": "Chang", "is_admin": false
                    })
                );
                assert!(body.get("admin_only").is_none());
            }
        }
    }
}
