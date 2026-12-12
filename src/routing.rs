//! Every request your application answers starts with a route that maps its method and URI to a
//! handler.
//!
//! Route files receive a [`Router`], which registers routes, groups, and resources. Handlers read
//! typed route parameters with [`Params`], and load models from them with [`RouteModel`] and
//! [`Bound`]. To generate a URL to a route from its handler, use the [`url`](crate::url) module.
//! To learn more, check out the
//! [routing guide](https://github.com/laravel/rust-framework/blob/0.x/docs/routing.md).
//!
//! ```
//! use laravel::routing::{Params, Router};
//!
//! async fn show(Params(id): Params<u64>) -> String {
//!     format!("User {id}")
//! }
//!
//! pub fn routes(route: &mut Router) {
//!     route.get("/users/{user}", show);
//! }
//! ```

pub(crate) use laravel_http::routing::*;
#[doc(hidden)]
pub use laravel_http::routing::{__AddAction, __Missing, __Parameter, __Probe, __SkipAction, __debug};
#[doc(inline)]
pub use laravel_http::routing::{
    Action, Actions, Bound, CurrentRoute, Handler, Params, Resource, ResourceRoutes, Route, RouteGroup, RouteHandler,
    RouteInfo, RouteModel, RouteTable, Router, Routing, debug_handler, resource,
};

/// Send a request through the application's router and middleware, in-process, and return its
/// response.
///
/// The request runs like one from a client: it gets its own [context](crate::context), request id,
/// session, and CSRF check, and passes through the global and route middleware. Inside a handler,
/// this is the way to call another route without an HTTP round trip.
///
/// Nothing is added to the request. Without a [`ConnectInfo`](axum::extract::ConnectInfo)
/// extension, the client address is unknown (`0.0.0.0`) and forwarded headers are ignored: copy
/// the current request's extension, or insert one. To act as a user, call
/// [`RequestUser::insert`](crate::auth::RequestUser::insert) on the request's extensions, and to
/// seed the session, insert a [`SessionSeed`](crate::session::SessionSeed).
///
/// ```no_run
/// use axum::body::Body;
/// use axum::extract::ConnectInfo;
/// use axum::response::Response;
/// use laravel::Result;
///
/// async fn proxy() -> Result<Response> {
///     let mut request = http::Request::get("/health").body(Body::empty())?;
///     request
///         .extensions_mut()
///         .insert(ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 0))));
///
///     laravel::routing::dispatch(request).await
/// }
/// ```
///
/// # Errors
///
/// Returns an error outside an application context, and when the router is gone: after
/// [`Application::into_router`](crate::Application::into_router) once every `Application` clone
/// is dropped.
pub async fn dispatch(request: http::Request<axum::body::Body>) -> crate::Result<axum::response::Response> {
    use crate::context::Internals as _;
    use tower::ServiceExt as _;

    let context = crate::context::Context::current()
        .ok_or_else(|| crate::Error::msg("`laravel::routing::dispatch` can only be used inside the application"))?;
    let router = context
        .part::<crate::foundation::RouterHandle>()
        .router()
        .ok_or_else(|| crate::Error::msg("the application's router is gone, so the request can't be dispatched"))?;

    Ok(axum::Router::clone(&router)
        .oneshot(request)
        .await
        .unwrap_or_else(|never| match never {}))
}
