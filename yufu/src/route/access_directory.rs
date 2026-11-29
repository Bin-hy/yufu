use super::{
    developer::{ManagementResponse, response, single_key},
    identity_browser::IdentityRequest,
};
use crate::{
    AppState,
    domain::identity::error::IdentityError,
    service::identity::{
        access_batch::{AccessBatchMutation, AccessBatchService, AssignmentChange},
        access_directory::AccessDirectoryService,
        browser,
        repository::PgIdentityRepository,
    },
};
use axum::{
    Extension, Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    routing::{get, patch},
};
use http::HeaderMap;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

pub fn get_routes() -> Router<AppState> {
    Router::new()
        .route("/admin/access/apps", get(apps))
        .route("/admin/access/apps/{id}", get(app))
        .route("/admin/access/apps/{id}/members", get(app_members))
        .route("/admin/access/groups", get(groups))
        .route("/admin/access/groups/{id}", get(group))
        .route("/admin/access/groups/{id}/members", get(group_members))
        .route("/admin/access/groups/{id}/apps", get(group_apps))
        .route("/admin/access/accounts", get(accounts))
        .route("/admin/access/accounts/{id}", get(account))
        .route("/admin/access/accounts/{id}/apps", get(account_apps))
        .route("/admin/access/assignments", patch(batch_assignments))
        .route("/admin/groups/{id}/members", patch(batch_group_members))
        .route(
            "/admin/apps/{id}/environments/{env}/test-users",
            patch(batch_test_users),
        )
}

fn batch_service(state: &AppState) -> Result<AccessBatchService, IdentityError> {
    let clock = state.security_clock()?;
    Ok(AccessBatchService::new(
        Arc::new(PgIdentityRepository::new(
            state.database.connection.clone(),
            clock.clone(),
        )),
        clock,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignmentsBody {
    present: bool,
    changes: Vec<AssignmentChange>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupMembersBody {
    present: bool,
    user_ids: Vec<i32>,
    expected_revision: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TestUsersBody {
    present: bool,
    user_ids: Vec<i32>,
    expected_revision: u64,
}

fn service(state: &AppState) -> Result<AccessDirectoryService, IdentityError> {
    let clock = state.security_clock()?;
    Ok(AccessDirectoryService::new(
        Arc::new(PgIdentityRepository::new(
            state.database.connection.clone(),
            clock.clone(),
        )),
        clock,
    ))
}

fn default_limit() -> u32 {
    25
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppPage {
    #[serde(default)]
    after: i32,
    #[serde(default = "default_limit")]
    limit: u32,
    q: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountPage {
    #[serde(default)]
    after: i32,
    #[serde(default = "default_limit")]
    limit: u32,
    q: Option<String>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupPage {
    after: Option<Uuid>,
    #[serde(default = "default_limit")]
    limit: u32,
    q: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChildPage {
    #[serde(default)]
    after: i32,
    #[serde(default = "default_limit")]
    limit: u32,
    q: Option<String>,
}

async fn apps(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    query: Result<Query<AppPage>, QueryRejection>,
) -> ManagementResponse {
    let result = async {
        let Query(page) = query.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?
            .apps(
                &secret,
                page.after,
                page.limit,
                page.q.as_deref(),
                &context.budget,
            )
            .await
    }
    .await;
    response(result, context.id)
}

async fn app(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
) -> ManagementResponse {
    let result = async {
        let Path(id) = path.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?.app(&secret, id, &context.budget).await
    }
    .await;
    response(result, context.id)
}

async fn app_members(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
    query: Result<Query<ChildPage>, QueryRejection>,
) -> ManagementResponse {
    let result = async {
        let Path(id) = path.map_err(|_| IdentityError::InvalidInput)?;
        let Query(page) = query.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?
            .app_members(
                &secret,
                id,
                page.after,
                page.limit,
                page.q.as_deref(),
                &context.budget,
            )
            .await
    }
    .await;
    response(result, context.id)
}

async fn groups(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    query: Result<Query<GroupPage>, QueryRejection>,
) -> ManagementResponse {
    let result = async {
        let Query(page) = query.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?
            .groups(
                &secret,
                page.after,
                page.limit,
                page.q.as_deref(),
                &context.budget,
            )
            .await
    }
    .await;
    response(result, context.id)
}

async fn group(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    path: Result<Path<Uuid>, PathRejection>,
) -> ManagementResponse {
    let result = async {
        let Path(id) = path.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?.group(&secret, id, &context.budget).await
    }
    .await;
    response(result, context.id)
}

async fn group_members(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ChildPage>, QueryRejection>,
) -> ManagementResponse {
    let result = async {
        let Path(id) = path.map_err(|_| IdentityError::InvalidInput)?;
        let Query(page) = query.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?
            .group_members(
                &secret,
                id,
                page.after,
                page.limit,
                page.q.as_deref(),
                &context.budget,
            )
            .await
    }
    .await;
    response(result, context.id)
}

async fn group_apps(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ChildPage>, QueryRejection>,
) -> ManagementResponse {
    let result = async {
        let Path(id) = path.map_err(|_| IdentityError::InvalidInput)?;
        let Query(page) = query.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?
            .group_apps(
                &secret,
                id,
                page.after,
                page.limit,
                page.q.as_deref(),
                &context.budget,
            )
            .await
    }
    .await;
    response(result, context.id)
}

async fn accounts(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    query: Result<Query<AccountPage>, QueryRejection>,
) -> ManagementResponse {
    let result = async {
        let Query(page) = query.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?
            .accounts(
                &secret,
                page.after,
                page.limit,
                page.q.as_deref(),
                page.enabled,
                &context.budget,
            )
            .await
    }
    .await;
    response(result, context.id)
}

async fn account(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
) -> ManagementResponse {
    let result = async {
        let Path(id) = path.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?.account(&secret, id, &context.budget).await
    }
    .await;
    response(result, context.id)
}

async fn account_apps(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
    query: Result<Query<ChildPage>, QueryRejection>,
) -> ManagementResponse {
    let result = async {
        let Path(id) = path.map_err(|_| IdentityError::InvalidInput)?;
        let Query(page) = query.map_err(|_| IdentityError::InvalidInput)?;
        let secret = browser::read_sso_cookie(&state.config, &headers)?;
        service(&state)?
            .account_apps(
                &secret,
                id,
                page.after,
                page.limit,
                page.q.as_deref(),
                &context.budget,
            )
            .await
    }
    .await;
    response(result, context.id)
}

async fn batch_assignments(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    body: Result<Json<AssignmentsBody>, JsonRejection>,
) -> ManagementResponse {
    let result = async {
        let Json(body) = body.map_err(|_| IdentityError::InvalidInput)?;
        let evidence = browser::verify_write(
            &state.config,
            state.security_clock()?.as_ref(),
            &headers,
            None,
            &context.budget,
        )?;
        let receipt = batch_service(&state)?
            .mutate(
                &evidence,
                AccessBatchMutation::SetAssignments {
                    present: body.present,
                    changes: body.changes,
                },
                single_key(&headers)?,
                context.id,
                &context.budget,
            )
            .await?;
        Ok::<_, IdentityError>(serde_json::json!({
            "operation_id": receipt.operation_id,
            "summary": receipt.summary,
        }))
    }
    .await;
    response(result, context.id)
}

async fn batch_group_members(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<GroupMembersBody>, JsonRejection>,
) -> ManagementResponse {
    let result = async {
        let Path(group_id) = path.map_err(|_| IdentityError::InvalidInput)?;
        let Json(body) = body.map_err(|_| IdentityError::InvalidInput)?;
        let evidence = browser::verify_write(
            &state.config,
            state.security_clock()?.as_ref(),
            &headers,
            None,
            &context.budget,
        )?;
        let receipt = batch_service(&state)?
            .mutate(
                &evidence,
                AccessBatchMutation::SetGroupMembers {
                    group_id,
                    present: body.present,
                    user_ids: body.user_ids,
                    expected_revision: body.expected_revision,
                },
                single_key(&headers)?,
                context.id,
                &context.budget,
            )
            .await?;
        Ok::<_, IdentityError>(serde_json::json!({
            "operation_id": receipt.operation_id,
            "summary": receipt.summary,
        }))
    }
    .await;
    response(result, context.id)
}

async fn batch_test_users(
    State(state): State<AppState>,
    Extension(context): Extension<IdentityRequest>,
    headers: HeaderMap,
    path: Result<Path<(i32, Uuid)>, PathRejection>,
    body: Result<Json<TestUsersBody>, JsonRejection>,
) -> ManagementResponse {
    let result = async {
        let Path((application_id, environment_id)) =
            path.map_err(|_| IdentityError::InvalidInput)?;
        let Json(body) = body.map_err(|_| IdentityError::InvalidInput)?;
        let evidence = browser::verify_write(
            &state.config,
            state.security_clock()?.as_ref(),
            &headers,
            None,
            &context.budget,
        )?;
        let receipt = batch_service(&state)?
            .mutate(
                &evidence,
                AccessBatchMutation::SetTestUsers {
                    application_id,
                    environment_id,
                    present: body.present,
                    user_ids: body.user_ids,
                    expected_revision: body.expected_revision,
                },
                single_key(&headers)?,
                context.id,
                &context.budget,
            )
            .await?;
        Ok::<_, IdentityError>(serde_json::json!({
            "operation_id": receipt.operation_id,
            "summary": receipt.summary,
        }))
    }
    .await;
    response(result, context.id)
}
