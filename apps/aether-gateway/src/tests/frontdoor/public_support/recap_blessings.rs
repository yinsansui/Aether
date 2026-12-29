use super::*;
use aether_data::repository::usage::SqlxUsageReadRepository;
use reqwest::{Client, Method, Response};
use serde_json::Value;

async fn check(response: Response, status: StatusCode) -> Value {
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()["cache-control"], "no-store");
    response.json().await.unwrap()
}

async fn next_blessing(stream: &mut Response) -> Value {
    let mut frame = Vec::new();
    while !frame.ends_with(b"\n\n") {
        frame.extend_from_slice(&stream.chunk().await.unwrap().unwrap());
    }
    let frame = String::from_utf8(frame).unwrap();
    let mut lines = frame.lines();
    assert_eq!(lines.next(), Some("event: blessing"));
    let id = lines.next().unwrap().strip_prefix("id: ").unwrap();
    let data = lines.next().unwrap().strip_prefix("data: ").unwrap();
    let item: Value = serde_json::from_str(data).unwrap();
    assert_eq!(item["id"], id);
    item
}

async fn expire_cooldown(pool: &sqlx::PgPool, user_id: &str) {
    sqlx::query(
        "UPDATE annual_recap_blessings SET created_at = created_at - interval '1 minute'
         WHERE user_id = $1::uuid AND year = 2026",
    )
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn recap_blessings_require_login() {
    let (url, server) = start_server(build_router_with_state(AppState::new().unwrap())).await;
    let client = Client::new();
    for (method, suffix) in [
        (Method::GET, ""),
        (Method::POST, ""),
        (Method::GET, "/stream"),
    ] {
        let response = client
            .request(
                method,
                format!("{url}/api/users/me/recap/2026/blessings{suffix}"),
            )
            .json(&json!({"content":"hello"}))
            .send()
            .await
            .unwrap();
        check(response, StatusCode::UNAUTHORIZED).await;
    }
    server.abort();
}

#[tokio::test]
async fn recap_blessings_postgres_gateway_roundtrip() {
    let Ok(url) = std::env::var("AETHER_TEST_POSTGRES_URL") else {
        eprintln!("skipping recap blessings integration test without AETHER_TEST_POSTGRES_URL");
        return;
    };
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    aether_data::lifecycle::migrate::run_migrations(&pool)
        .await
        .unwrap();
    let now = Utc::now();
    let mut user = sample_auth_user(now);
    let id = uuid::Uuid::new_v4().to_string();
    user.id = id.clone();
    user.display_name = Some("  真实署名  ".into());
    user.role = "admin".into();
    let token = build_test_auth_token(
        "access",
        serde_json::Map::from_iter([
            ("user_id".to_string(), json!(id)),
            ("role".to_string(), json!(user.role)),
            (
                "created_at".to_string(),
                json!(user.created_at.map(|v| v.to_rfc3339())),
            ),
            ("session_id".to_string(), json!("blessings-session")),
        ]),
        now + chrono::Duration::hours(1),
    );
    let (base, _, gateway, upstream) = start_auth_gateway_with_usage_state(
        user,
        sample_auth_wallet(&id, now),
        [sample_auth_session(
            &id,
            "blessings-session",
            "device",
            "refresh",
            now,
        )],
        Arc::new(SqlxUsageReadRepository::new(pool.clone())),
    )
    .await;
    let client = Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let request = |method: Method, year: i16, suffix: &str| {
        client
            .request(
                method,
                format!("{base}/api/users/me/recap/{year}/blessings{suffix}"),
            )
            .bearer_auth(&token)
            .header("x-client-device-id", "device")
            .header("user-agent", "AetherTest/1.0")
    };
    let post = |year, content: &str| {
        request(Method::POST, year, "?username=preview")
            .json(&json!({"content":content, "user_id":"fake", "author_name":"冒名"}))
            .send()
    };
    let anonymous_post = || {
        request(Method::POST, 2026, "?username=preview")
            .json(&json!({"content":"匿名祝福", "is_anonymous":true, "author_name":"冒名", "avatar_char":"假"}))
            .send()
    };
    for (method, year, suffix) in [
        (Method::GET, 2023, ""),
        (Method::POST, 2031, ""),
        (Method::GET, 2031, "/stream"),
    ] {
        let response = request(method, year, suffix)
            .json(&json!({}))
            .send()
            .await
            .unwrap();
        check(response, StatusCode::BAD_REQUEST).await;
    }
    for (content, detail) in [
        (" \r\n ".to_string(), "请输入祝福内容"),
        ("\u{1f389}".repeat(21), "祝福内容不能超过 20 个字"),
    ] {
        let error = check(post(2026, &content).await.unwrap(), StatusCode::BAD_REQUEST).await;
        assert_eq!(error["detail"], detail);
    }
    let mut stream = request(Method::GET, 2026, "/stream").send().await.unwrap();
    assert_eq!(stream.status(), StatusCode::OK);
    assert_eq!(stream.headers()["cache-control"], "no-store");
    assert_eq!(stream.headers()["x-accel-buffering"], "no");
    assert_eq!(stream.headers()["content-type"], "text/event-stream");
    check(post(2025, "other").await.unwrap(), StatusCode::CREATED).await;
    let twenty = "新\u{1f389}".repeat(10);
    let padded = format!(" {twenty} ");
    let (first, second) = tokio::join!(post(2026, &padded), post(2026, &padded));
    let (mut first, mut second) = (first.unwrap(), second.unwrap());
    if second.status() == StatusCode::CREATED {
        std::mem::swap(&mut first, &mut second);
    }
    let created = check(first, StatusCode::CREATED).await;
    assert_eq!(created["user_id"], id);
    assert_eq!(created["author_name"], "真实署名");
    assert_eq!(created["avatar_char"], "真");
    assert_eq!(created["is_anonymous"], false);
    assert_eq!(created["year"], 2026);
    assert_eq!(created["content"], twenty);
    let error = check(second, StatusCode::TOO_MANY_REQUESTS).await;
    assert_eq!(error["detail"], "发送太快啦，请稍等几秒再试");

    assert_eq!(next_blessing(&mut stream).await, created);
    let error = check(
        anonymous_post().await.unwrap(),
        StatusCode::TOO_MANY_REQUESTS,
    )
    .await;
    assert_eq!(error["detail"], "发送太快啦，请稍等几秒再试");
    expire_cooldown(&pool, &id).await;
    let anonymous = check(anonymous_post().await.unwrap(), StatusCode::CREATED).await;
    assert_eq!(anonymous.get("user_id"), Some(&Value::Null));
    assert_eq!(anonymous["is_anonymous"], true);
    assert_eq!(anonymous["author_name"], "匿名");
    assert_eq!(anonymous["avatar_char"], "匿");
    assert_eq!(anonymous["content"], "匿名祝福");
    assert!(!anonymous.to_string().contains(&id));
    assert!(!anonymous.to_string().contains("真实署名"));
    assert_eq!(next_blessing(&mut stream).await, anonymous);
    drop(stream);
    let error = check(
        post(2026, "实名").await.unwrap(),
        StatusCode::TOO_MANY_REQUESTS,
    )
    .await;
    assert_eq!(error["detail"], "发送太快啦，请稍等几秒再试");

    // Even a stored real name must not be exposed by a later list request.
    let stored_user: String = sqlx::query_scalar(
        "UPDATE annual_recap_blessings SET author_name = '真实署名'
         WHERE id = $1::uuid AND is_anonymous RETURNING user_id::text",
    )
    .bind(anonymous["id"].as_str().unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored_user, id);
    sqlx::query("INSERT INTO annual_recap_blessings (id, year, user_id, author_name, content, created_at)
                 SELECT gen_random_uuid(), 2026, $1::uuid, '  yang', 'hello', now() - interval '1 hour'
                 FROM generate_series(1, 8)")
        .bind(&id).execute(&pool).await.unwrap();
    let list = check(
        request(Method::GET, 2026, "").send().await.unwrap(),
        StatusCode::OK,
    )
    .await;
    let items = list["items"].as_array().unwrap();
    assert!(items.contains(&anonymous));
    let named = items
        .iter()
        .find(|item| item["id"] == created["id"])
        .unwrap();
    assert_eq!(named["user_id"], id);
    assert_eq!(named["avatar_char"], "真");
    let english = items
        .iter()
        .find(|item| item["user_id"] == id && item["content"] == "hello")
        .unwrap();
    assert_eq!(english["is_anonymous"], false);
    assert_eq!(english["avatar_char"], "Y");

    expire_cooldown(&pool, &id).await;
    let error = check(
        anonymous_post().await.unwrap(),
        StatusCode::TOO_MANY_REQUESTS,
    )
    .await;
    assert_eq!(error["detail"], "今年已送出 10 条满满祝福啦");
    let error = check(
        post(2026, "第十一条").await.unwrap(),
        StatusCode::TOO_MANY_REQUESTS,
    )
    .await;
    assert_eq!(error["detail"], "今年已送出 10 条满满祝福啦");
    sqlx::query("DELETE FROM annual_recap_blessings WHERE user_id = $1::uuid")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    gateway.abort();
    upstream.abort();
}
