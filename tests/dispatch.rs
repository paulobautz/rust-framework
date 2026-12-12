use std::net::SocketAddr;

use laravel::Application;
use laravel::axum::body::Body;
use laravel::axum::extract::ConnectInfo;
use laravel::axum::response::Response as AxumResponse;
use laravel::config::Env;
use laravel::config::session::Driver;
use laravel::crypt::{Cipher, Encrypter};
use laravel::http::{HeaderValue, Next, Request, Response, middleware};
use laravel::testing::MakesHttpRequests;

#[middleware]
async fn stamp(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert("x-stamp", HeaderValue::from_static("inner"));

    response
}

/// Sends `method uri` through the application's router, carrying the caller's address.
async fn forward(request: &Request, method: http::Method, uri: &str) -> laravel::Result<AxumResponse> {
    let mut forwarded = http::Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "localhost")
        .body(Body::empty())?;
    if let Some(info) = request.extension::<ConnectInfo<SocketAddr>>() {
        forwarded.extensions_mut().insert(ConnectInfo(info.0));
    }

    laravel::routing::dispatch(forwarded).await
}

fn application() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.app.key = Some(Encrypter::generate_key(Cipher::Aes256Cbc));
            config.session.driver = Driver::Memory;
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/outer", |request: Request| async move {
                    forward(&request, http::Method::GET, "/inner").await
                });
                route.get("/outer-post", |request: Request| async move {
                    forward(&request, http::Method::POST, "/inner").await
                });
                route
                    .get("/inner", |request: Request| async move {
                        Ok::<_, laravel::Error>(format!("{} {}", request.ip(), request.session()?.id().len()))
                    })
                    .middleware(stamp);
                route.post("/inner", || async { "unreachable" });
                route.get("/probe", || async {
                    let request = http::Request::get("/inner").body(Body::empty())?;
                    let error = laravel::routing::dispatch(request).await.unwrap_err();

                    Ok::<_, laravel::Error>(error.to_string())
                });
            });
        })
        .create()
}

#[tokio::test]
async fn a_handler_dispatches_through_the_full_stack_and_returns_the_inner_response() {
    let response = application().get("/outer").with_ip([203, 0, 113, 9]).await;

    response.assert_ok().assert_header("x-stamp", "inner");
    // The inner request ran through the session middleware and kept the caller's address.
    assert_eq!(response.text(), "203.0.113.9 40");
}

#[tokio::test]
async fn a_dispatched_request_is_checked_for_csrf() {
    application().get("/outer-post").await.assert_status(403);
}

#[tokio::test]
async fn dispatch_fails_outside_the_application() {
    let request = http::Request::get("/inner").body(Body::empty()).unwrap();

    let error = laravel::routing::dispatch(request).await.unwrap_err();

    assert!(error.to_string().contains("inside the application"), "{error}");
}

#[tokio::test]
async fn dispatch_fails_once_the_application_is_gone() {
    use tower::ServiceExt as _;

    let app = application();
    app.boot().await.unwrap();
    let router = app.into_router();
    let request = http::Request::get("/probe")
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();
    let body = laravel::axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();

    assert!(String::from_utf8_lossy(&body).contains("router is gone"));
}
