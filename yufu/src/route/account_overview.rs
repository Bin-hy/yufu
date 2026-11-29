use super::{
    developer::{ManagementResponse, response},
    identity_browser::IdentityRequest,
};
use crate::{
    AppState,
    domain::identity::error::IdentityError,
    service::identity::{
        account_overview::AccountOverviewService, browser, repository::PgIdentityRepository,
    },
};
use axum::{Extension, Router, extract::State, routing::get};
use http::HeaderMap;
use std::sync::Arc;

pub fn get_routes() -> Router<AppState> {
    Router::new()
        .route("/account/overview", get(overview))
        .route("/developer/overview", get(developer_overview))
}

fn service(state: &AppState) -> Result<AccountOverviewService, IdentityError> {
    let clock = state.security_clock()?;
    Ok(AccountOverviewService::new(
        Arc::new(PgIdentityRepository::new(
            state.database.connection.clone(),
            clock.clone(),
        )),
        clock,
    ))
}

async fn overview(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
) -> ManagementResponse {
    let result = async {
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?.overview(&secret, &context.budget).await
    }
    .await;
    response(result, context.id)
}

async fn developer_overview(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
) -> ManagementResponse {
    let result = async {
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?
            .developer_overview(&secret, &context.budget)
            .await
    }
    .await;
    response(result, context.id)
}
