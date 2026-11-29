use super::repository::pg::{get, unsigned};
use crate::domain::identity::{
    access::{AccessSource, AccessSourceKind},
    access_directory::*,
    error::IdentityError,
};
use crate::service::security::repository::PgSecurityTransaction;
use sea_orm::QueryResult;
use std::collections::HashMap;
use uuid::Uuid;

fn page<T, C: Copy>(mut items: Vec<T>, limit: u32, cursor: impl Fn(&T) -> C) -> AccessPage<T, C> {
    let has_more = items.len() > limit as usize;
    items.truncate(limit as usize);
    let next = if has_more {
        items.last().map(cursor)
    } else {
        None
    };
    AccessPage { items, next }
}

fn id_list(ids: &[i32]) -> Option<String> {
    (!ids.is_empty()).then(|| {
        ids.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    })
}

fn source(row: &QueryResult) -> Result<(i32, AccessSource), IdentityError> {
    let kind = match get::<String>(row, "kind")?.as_str() {
        "direct" => AccessSourceKind::Direct,
        "group" => AccessSourceKind::Group,
        "maintainer" => AccessSourceKind::Maintainer,
        "test_user" => AccessSourceKind::TestUser,
        _ => return Err(IdentityError::DependencyUnavailable),
    };
    Ok((
        get(row, "entity_id")?,
        AccessSource {
            kind,
            source_id: get(row, "source_id")?,
            label: get(row, "label")?,
        },
    ))
}

fn app_counts(row: &QueryResult) -> Result<AccessAppCounts, IdentityError> {
    Ok(AccessAppCounts {
        direct_users: unsigned(get::<i64>(row, "direct_users")?)?,
        direct_groups: unsigned(get::<i64>(row, "direct_groups")?)?,
        effective_users: unsigned(get::<i64>(row, "effective_users")?)?,
        test_users: unsigned(get::<i64>(row, "test_users")?)?,
    })
}

fn account_counts(row: &QueryResult) -> Result<(u64, u64, u64), IdentityError> {
    Ok((
        unsigned(get::<i64>(row, "direct_apps")?)?,
        unsigned(get::<i64>(row, "inherited_apps")?)?,
        unsigned(get::<i64>(row, "effective_apps")?)?,
    ))
}

impl PgSecurityTransaction {
    pub(crate) async fn identity_access_read(
        &mut self,
        query: AccessQuery,
    ) -> Result<AccessResult, IdentityError> {
        match query {
            AccessQuery::Apps {
                after,
                limit,
                search,
            } => Ok(AccessResult::Apps(
                self.access_apps(after, limit, search.as_deref()).await?,
            )),
            AccessQuery::AppDetail { application_id } => Ok(AccessResult::AppDetail(
                self.access_app_detail(application_id).await?,
            )),
            AccessQuery::AppMembers {
                application_id,
                after,
                limit,
                search,
            } => Ok(AccessResult::AppMembers(
                self.access_app_members(application_id, after, limit, search.as_deref())
                    .await?,
            )),
            AccessQuery::Groups {
                after,
                limit,
                search,
            } => Ok(AccessResult::Groups(
                self.access_groups(after, limit, search.as_deref()).await?,
            )),
            AccessQuery::GroupDetail { group_id } => Ok(AccessResult::GroupDetail(
                self.access_group_detail(group_id).await?,
            )),
            AccessQuery::GroupMembers {
                group_id,
                after,
                limit,
                search,
            } => Ok(AccessResult::GroupMembers(
                self.access_group_members(group_id, after, limit, search.as_deref())
                    .await?,
            )),
            AccessQuery::GroupApps {
                group_id,
                after,
                limit,
                search,
            } => Ok(AccessResult::GroupApps(
                self.access_group_apps(group_id, after, limit, search.as_deref())
                    .await?,
            )),
            AccessQuery::Accounts {
                after,
                limit,
                search,
                enabled,
            } => Ok(AccessResult::Accounts(
                self.access_accounts(after, limit, search.as_deref(), enabled)
                    .await?,
            )),
            AccessQuery::AccountDetail { user_id } => Ok(AccessResult::AccountDetail(
                self.access_account_detail(user_id).await?,
            )),
            AccessQuery::AccountApps {
                user_id,
                after,
                limit,
                search,
            } => Ok(AccessResult::AccountApps(
                self.access_account_apps(user_id, after, limit, search.as_deref())
                    .await?,
            )),
        }
    }

    async fn access_apps(
        &self,
        after: i32,
        limit: u32,
        search: Option<&str>,
    ) -> Result<AccessPage<AccessAppSummary, i32>, IdentityError> {
        let pattern = search.map(str::to_owned);
        let rows = self.identity_rows(
            "SELECT a.id,a.name,a.description,a.lifecycle,a.identity_revision,
                EXISTS(SELECT 1 FROM identity_app_approval p JOIN identity_app_environment e ON e.id=p.environment_id WHERE e.application_id=a.id AND p.status='pending') AS pending_approval,
                (SELECT COUNT(*) FROM identity_app_assignment x WHERE x.application_id=a.id AND x.target_kind='user') AS direct_users,
                (SELECT COUNT(*) FROM identity_app_assignment x WHERE x.application_id=a.id AND x.target_kind='group') AS direct_groups,
                (SELECT COUNT(DISTINCT u) FROM (
                    SELECT x.user_id AS u FROM identity_app_assignment x WHERE x.application_id=a.id AND x.target_kind='user'
                    UNION
                    SELECT gm.user_id FROM identity_app_assignment x JOIN identity_group_member gm ON gm.group_id=x.group_id WHERE x.application_id=a.id AND x.target_kind='group'
                ) effective) AS effective_users,
                (SELECT COUNT(*) FROM identity_app_test_user t JOIN identity_app_environment e ON e.id=t.environment_id WHERE e.application_id=a.id AND e.kind='development') AS test_users
             FROM application a
             WHERE a.management_state='managed' AND a.id>$1
               AND ($3::text IS NULL OR POSITION(lower($3) IN lower(a.name))>0 OR POSITION(lower($3) IN lower(a.app_key))>0 OR a.id::text=$3)
             ORDER BY a.id LIMIT $2",
            vec![after.into(), i64::from(limit + 1).into(), pattern.into()],
        ).await?;
        let items = rows
            .into_iter()
            .map(|row| {
                Ok(AccessAppSummary {
                    application_id: get(&row, "id")?,
                    name: get(&row, "name")?,
                    description: get(&row, "description")?,
                    active: get::<String>(&row, "lifecycle")? == "active",
                    pending_approval: get(&row, "pending_approval")?,
                    revision: unsigned(get(&row, "identity_revision")?)?,
                    counts: app_counts(&row)?,
                })
            })
            .collect::<Result<Vec<_>, IdentityError>>()?;
        Ok(page(items, limit, |item| item.application_id))
    }

    async fn access_app_detail(
        &self,
        application_id: i32,
    ) -> Result<AccessAppDetail, IdentityError> {
        let rows = self
            .identity_rows(
                "SELECT id,name,lifecycle,identity_revision FROM application WHERE id=$1 AND management_state='managed'",
                vec![application_id.into()],
            )
            .await?;
        let row = rows.first().ok_or(IdentityError::NotFound)?;
        let environments = self
            .identity_rows(
                "SELECT id FROM identity_app_environment WHERE application_id=$1 AND kind='development'",
                vec![application_id.into()],
            )
            .await?;
        let development_environment_id = get(
            environments
                .first()
                .ok_or(IdentityError::DependencyUnavailable)?,
            "id",
        )?;
        let counts = app_counts(&self.identity_one(
            "SELECT
                (SELECT COUNT(*) FROM identity_app_assignment WHERE application_id=$1 AND target_kind='user') AS direct_users,
                (SELECT COUNT(*) FROM identity_app_assignment WHERE application_id=$1 AND target_kind='group') AS direct_groups,
                (SELECT COUNT(DISTINCT u) FROM (
                    SELECT user_id AS u FROM identity_app_assignment WHERE application_id=$1 AND target_kind='user'
                    UNION
                    SELECT gm.user_id FROM identity_app_assignment x JOIN identity_group_member gm ON gm.group_id=x.group_id WHERE x.application_id=$1 AND x.target_kind='group'
                ) effective) AS effective_users,
                (SELECT COUNT(*) FROM identity_app_test_user t JOIN identity_app_environment e ON e.id=t.environment_id WHERE e.application_id=$1 AND e.kind='development') AS test_users",
            vec![application_id.into()],
        ).await?)?;
        Ok(AccessAppDetail {
            application_id,
            name: get(row, "name")?,
            active: get::<String>(row, "lifecycle")? == "active",
            revision: unsigned(get(row, "identity_revision")?)?,
            development_environment_id,
            direct_assignments: self
                .identity_assignment_target_summaries(application_id)
                .await?
                .into_iter()
                .map(|item| AccessDirectTarget {
                    target: item.target,
                    label: item.label,
                    secondary: item.secondary,
                })
                .collect(),
            test_users: self
                .identity_test_user_summaries(application_id)
                .await?
                .into_iter()
                .map(|item| AccessTestUser {
                    user_id: item.user_id,
                    environment_id: item.environment_id,
                    username: item.username,
                    nickname: item.nickname,
                })
                .collect(),
            counts,
        })
    }

    async fn access_app_members(
        &self,
        application_id: i32,
        after: i32,
        limit: u32,
        search: Option<&str>,
    ) -> Result<AccessPage<EffectiveMember, i32>, IdentityError> {
        let pattern = search.map(str::to_owned);
        let rows = self.identity_rows(
            "WITH effective AS (
                SELECT x.user_id FROM identity_app_assignment x WHERE x.application_id=$1 AND x.target_kind='user'
                UNION
                SELECT gm.user_id FROM identity_app_assignment x JOIN identity_group_member gm ON gm.group_id=x.group_id WHERE x.application_id=$1 AND x.target_kind='group'
             )
             SELECT u.id,u.username,u.nickname,u.enabled
             FROM effective e JOIN \"user\" u ON u.id=e.user_id
             WHERE u.id>$2
               AND ($4::text IS NULL OR POSITION(lower($4) IN lower(u.username))>0 OR POSITION(lower($4) IN lower(COALESCE(u.nickname,'')))>0 OR u.id::text=$4)
             ORDER BY u.id LIMIT $3",
            vec![application_id.into(), after.into(), i64::from(limit + 1).into(), pattern.into()],
        ).await?;
        let mut items = rows
            .into_iter()
            .map(|row| {
                Ok(EffectiveMember {
                    user_id: get(&row, "id")?,
                    username: get(&row, "username")?,
                    nickname: get::<Option<String>>(&row, "nickname")?.unwrap_or_default(),
                    enabled: get(&row, "enabled")?,
                    sources: Vec::new(),
                })
            })
            .collect::<Result<Vec<_>, IdentityError>>()?;
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next = if more {
            items.last().map(|item| item.user_id)
        } else {
            None
        };
        let ids = items.iter().map(|item| item.user_id).collect::<Vec<_>>();
        if let Some(ids) = id_list(&ids) {
            let sources = self.identity_rows(
                &format!(
                    "SELECT x.user_id AS entity_id,'direct'::text AS kind,x.user_id::text AS source_id,'直接分配'::text AS label
                     FROM identity_app_assignment x
                     WHERE x.application_id=$1 AND x.target_kind='user' AND x.user_id IN ({ids})
                     UNION ALL
                     SELECT gm.user_id,'group'::text,g.id::text,g.name
                     FROM identity_app_assignment x JOIN identity_group_member gm ON gm.group_id=x.group_id JOIN identity_user_group g ON g.id=x.group_id
                     WHERE x.application_id=$1 AND x.target_kind='group' AND gm.user_id IN ({ids})"
                ),
                vec![application_id.into()],
            ).await?;
            let mut by_user: HashMap<i32, Vec<AccessSource>> = HashMap::new();
            for row in sources {
                let (user_id, source) = source(&row)?;
                by_user.entry(user_id).or_default().push(source);
            }
            for item in &mut items {
                item.sources = by_user.remove(&item.user_id).unwrap_or_default();
            }
        }
        Ok(AccessPage { items, next })
    }

    async fn access_groups(
        &self,
        after: Option<Uuid>,
        limit: u32,
        search: Option<&str>,
    ) -> Result<AccessPage<AccessGroupSummary, Uuid>, IdentityError> {
        let pattern = search.map(str::to_owned);
        let rows = self.identity_rows(
            "SELECT g.id,g.name,g.description,g.revision,g.updated_at,
                (SELECT COUNT(*) FROM identity_group_member m WHERE m.group_id=g.id) AS member_count,
                (SELECT COUNT(*) FROM identity_app_assignment x WHERE x.group_id=g.id AND x.target_kind='group') AS app_count
             FROM identity_user_group g
             WHERE ($1::uuid IS NULL OR g.id>$1)
               AND ($3::text IS NULL OR POSITION(lower($3) IN lower(g.name))>0 OR g.id::text=$3)
             ORDER BY g.id LIMIT $2",
            vec![after.into(), i64::from(limit + 1).into(), pattern.into()],
        ).await?;
        let mut items = rows
            .into_iter()
            .map(|row| {
                Ok(AccessGroupSummary {
                    group_id: get(&row, "id")?,
                    name: get(&row, "name")?,
                    description: get(&row, "description")?,
                    revision: unsigned(get(&row, "revision")?)?,
                    member_count: unsigned(get::<i64>(&row, "member_count")?)?,
                    app_count: unsigned(get::<i64>(&row, "app_count")?)?,
                    updated_at: unsigned(get::<i64>(&row, "updated_at")?)? / 1000,
                })
            })
            .collect::<Result<Vec<_>, IdentityError>>()?;
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next = if more {
            items.last().map(|item| item.group_id)
        } else {
            None
        };
        Ok(AccessPage { items, next })
    }

    async fn access_group_detail(
        &self,
        group_id: Uuid,
    ) -> Result<AccessGroupDetail, IdentityError> {
        let rows = self.identity_rows(
            "SELECT g.id,g.name,g.description,g.revision,g.updated_at,
                (SELECT COUNT(*) FROM identity_group_member m WHERE m.group_id=g.id) AS member_count,
                (SELECT COUNT(*) FROM identity_app_assignment x WHERE x.group_id=g.id AND x.target_kind='group') AS app_count
             FROM identity_user_group g WHERE g.id=$1",
            vec![group_id.into()],
        ).await?;
        let row = rows.first().ok_or(IdentityError::NotFound)?;
        Ok(AccessGroupDetail {
            group_id: get(row, "id")?,
            name: get(row, "name")?,
            description: get(row, "description")?,
            revision: unsigned(get(row, "revision")?)?,
            member_count: unsigned(get::<i64>(row, "member_count")?)?,
            app_count: unsigned(get::<i64>(row, "app_count")?)?,
            updated_at: unsigned(get::<i64>(row, "updated_at")?)? / 1000,
        })
    }

    async fn access_group_members(
        &self,
        group_id: Uuid,
        after: i32,
        limit: u32,
        search: Option<&str>,
    ) -> Result<AccessPage<AccessGroupMember, i32>, IdentityError> {
        if self
            .identity_rows(
                "SELECT 1 AS present FROM identity_user_group WHERE id=$1",
                vec![group_id.into()],
            )
            .await?
            .is_empty()
        {
            return Err(IdentityError::NotFound);
        }
        let pattern = search.map(str::to_owned);
        let rows = self.identity_rows(
            "SELECT m.user_id,u.username,u.nickname,u.enabled
             FROM identity_group_member m JOIN \"user\" u ON u.id=m.user_id
             WHERE m.group_id=$1 AND m.user_id>$2
               AND ($4::text IS NULL OR POSITION(lower($4) IN lower(u.username))>0 OR POSITION(lower($4) IN lower(COALESCE(u.nickname,'')))>0 OR u.id::text=$4)
             ORDER BY m.user_id LIMIT $3",
            vec![group_id.into(), after.into(), i64::from(limit + 1).into(), pattern.into()],
        ).await?;
        let mut items = rows
            .into_iter()
            .map(|row| {
                Ok(AccessGroupMember {
                    user_id: get(&row, "user_id")?,
                    username: get(&row, "username")?,
                    nickname: get::<Option<String>>(&row, "nickname")?.unwrap_or_default(),
                    enabled: get(&row, "enabled")?,
                })
            })
            .collect::<Result<Vec<_>, IdentityError>>()?;
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next = if more {
            items.last().map(|item| item.user_id)
        } else {
            None
        };
        Ok(AccessPage { items, next })
    }

    async fn access_group_apps(
        &self,
        group_id: Uuid,
        after: i32,
        limit: u32,
        search: Option<&str>,
    ) -> Result<AccessPage<AccessGroupApp, i32>, IdentityError> {
        if self
            .identity_rows(
                "SELECT 1 AS present FROM identity_user_group WHERE id=$1",
                vec![group_id.into()],
            )
            .await?
            .is_empty()
        {
            return Err(IdentityError::NotFound);
        }
        let pattern = search.map(str::to_owned);
        let rows = self
            .identity_rows(
                "SELECT a.id,a.name,a.lifecycle,a.identity_revision
             FROM identity_app_assignment x JOIN application a ON a.id=x.application_id
             WHERE x.group_id=$1 AND x.target_kind='group' AND a.id>$2
               AND ($4::text IS NULL OR POSITION(lower($4) IN lower(a.name))>0 OR a.id::text=$4)
             ORDER BY a.id LIMIT $3",
                vec![
                    group_id.into(),
                    after.into(),
                    i64::from(limit + 1).into(),
                    pattern.into(),
                ],
            )
            .await?;
        let items = rows
            .into_iter()
            .map(|row| {
                Ok(AccessGroupApp {
                    application_id: get(&row, "id")?,
                    name: get(&row, "name")?,
                    active: get::<String>(&row, "lifecycle")? == "active",
                    revision: unsigned(get(&row, "identity_revision")?)?,
                })
            })
            .collect::<Result<Vec<_>, IdentityError>>()?;
        Ok(page(items, limit, |item| item.application_id))
    }

    async fn access_accounts(
        &self,
        after: i32,
        limit: u32,
        search: Option<&str>,
        enabled: Option<bool>,
    ) -> Result<AccessPage<AccessAccountSummary, i32>, IdentityError> {
        let pattern = search.map(str::to_owned);
        let rows = self.identity_rows(
            "SELECT u.id,u.username,u.nickname,u.enabled,u.developer_enabled,
                (SELECT COUNT(*) FROM identity_app_assignment x WHERE x.user_id=u.id AND x.target_kind='user') AS direct_apps,
                (SELECT COUNT(DISTINCT x.application_id) FROM identity_group_member gm JOIN identity_app_assignment x ON x.group_id=gm.group_id AND x.target_kind='group' WHERE gm.user_id=u.id) AS inherited_apps,
                (SELECT COUNT(*) FROM (
                    SELECT x.application_id FROM identity_app_assignment x WHERE x.user_id=u.id AND x.target_kind='user'
                    UNION
                    SELECT x.application_id FROM identity_group_member gm JOIN identity_app_assignment x ON x.group_id=gm.group_id AND x.target_kind='group' WHERE gm.user_id=u.id
                ) effective) AS effective_apps
             FROM \"user\" u
             WHERE u.id>$1
               AND ($3::text IS NULL OR POSITION(lower($3) IN lower(u.username))>0 OR POSITION(lower($3) IN lower(COALESCE(u.nickname,'')))>0 OR u.id::text=$3)
               AND ($4::bool IS NULL OR u.enabled=$4)
             ORDER BY u.id LIMIT $2",
            vec![after.into(), i64::from(limit + 1).into(), pattern.into(), enabled.into()],
        ).await?;
        let items = rows
            .into_iter()
            .map(|row| {
                let (direct_apps, inherited_apps, effective_apps) = account_counts(&row)?;
                Ok(AccessAccountSummary {
                    user_id: get(&row, "id")?,
                    username: get(&row, "username")?,
                    nickname: get::<Option<String>>(&row, "nickname")?.unwrap_or_default(),
                    enabled: get(&row, "enabled")?,
                    developer_enabled: get(&row, "developer_enabled")?,
                    direct_apps,
                    inherited_apps,
                    effective_apps,
                })
            })
            .collect::<Result<Vec<_>, IdentityError>>()?;
        Ok(page(items, limit, |item| item.user_id))
    }

    async fn access_account_detail(
        &self,
        user_id: i32,
    ) -> Result<AccessAccountDetail, IdentityError> {
        let rows = self
            .identity_rows(
                "SELECT id,username,nickname,enabled,developer_enabled FROM \"user\" WHERE id=$1",
                vec![user_id.into()],
            )
            .await?;
        let row = rows.first().ok_or(IdentityError::NotFound)?;
        let count_row = self.identity_one(
            "SELECT
                (SELECT COUNT(*) FROM identity_app_assignment x WHERE x.user_id=$1 AND x.target_kind='user') AS direct_apps,
                (SELECT COUNT(DISTINCT x.application_id) FROM identity_group_member gm JOIN identity_app_assignment x ON x.group_id=gm.group_id AND x.target_kind='group' WHERE gm.user_id=$1) AS inherited_apps,
                (SELECT COUNT(*) FROM (
                    SELECT x.application_id FROM identity_app_assignment x WHERE x.user_id=$1 AND x.target_kind='user'
                    UNION
                    SELECT x.application_id FROM identity_group_member gm JOIN identity_app_assignment x ON x.group_id=gm.group_id AND x.target_kind='group' WHERE gm.user_id=$1
                ) effective) AS effective_apps",
            vec![user_id.into()],
        ).await?;
        let (direct_apps, inherited_apps, effective_apps) = account_counts(&count_row)?;
        let direct_app_rows = self
            .identity_rows(
                "SELECT a.id,a.name,a.lifecycle,a.identity_revision
             FROM identity_app_assignment x JOIN application a ON a.id=x.application_id
             WHERE x.user_id=$1 AND x.target_kind='user'
             ORDER BY a.id LIMIT 1001",
                vec![user_id.into()],
            )
            .await?;
        if direct_app_rows.len() > 1000 {
            return Err(IdentityError::CapacityExceeded);
        }
        let groups = self.identity_rows(
            "SELECT g.id,g.name,g.revision,
                (SELECT COUNT(*) FROM identity_app_assignment x WHERE x.group_id=g.id AND x.target_kind='group') AS app_count
             FROM identity_group_member m JOIN identity_user_group g ON g.id=m.group_id
             WHERE m.user_id=$1 ORDER BY g.name,g.id LIMIT 1001",
            vec![user_id.into()],
        ).await?;
        if groups.len() > 1000 {
            return Err(IdentityError::CapacityExceeded);
        }
        Ok(AccessAccountDetail {
            user_id,
            username: get(row, "username")?,
            nickname: get::<Option<String>>(row, "nickname")?.unwrap_or_default(),
            enabled: get(row, "enabled")?,
            developer_enabled: get(row, "developer_enabled")?,
            direct_apps,
            inherited_apps,
            effective_apps,
            direct_applications: direct_app_rows
                .into_iter()
                .map(|app| {
                    Ok(AccessDirectApp {
                        application_id: get(&app, "id")?,
                        name: get(&app, "name")?,
                        active: get::<String>(&app, "lifecycle")? == "active",
                        revision: unsigned(get(&app, "identity_revision")?)?,
                    })
                })
                .collect::<Result<Vec<_>, IdentityError>>()?,
            groups: groups
                .into_iter()
                .map(|group| {
                    Ok(AccountGroupMembership {
                        group_id: get(&group, "id")?,
                        name: get(&group, "name")?,
                        app_count: unsigned(get::<i64>(&group, "app_count")?)?,
                        revision: unsigned(get(&group, "revision")?)?,
                    })
                })
                .collect::<Result<Vec<_>, IdentityError>>()?,
        })
    }

    async fn access_account_apps(
        &self,
        user_id: i32,
        after: i32,
        limit: u32,
        search: Option<&str>,
    ) -> Result<AccessPage<EffectiveApp, i32>, IdentityError> {
        if self
            .identity_rows(
                "SELECT 1 AS present FROM \"user\" WHERE id=$1",
                vec![user_id.into()],
            )
            .await?
            .is_empty()
        {
            return Err(IdentityError::NotFound);
        }
        let pattern = search.map(str::to_owned);
        let rows = self.identity_rows(
            "WITH effective AS (
                SELECT x.application_id FROM identity_app_assignment x WHERE x.user_id=$1 AND x.target_kind='user'
                UNION
                SELECT x.application_id FROM identity_group_member gm JOIN identity_app_assignment x ON x.group_id=gm.group_id AND x.target_kind='group' WHERE gm.user_id=$1
             )
             SELECT a.id,a.name,a.lifecycle,a.identity_revision
             FROM effective e JOIN application a ON a.id=e.application_id
             WHERE a.id>$2
               AND ($4::text IS NULL OR POSITION(lower($4) IN lower(a.name))>0 OR a.id::text=$4)
             ORDER BY a.id LIMIT $3",
            vec![user_id.into(), after.into(), i64::from(limit + 1).into(), pattern.into()],
        ).await?;
        let mut items = rows
            .into_iter()
            .map(|row| {
                Ok(EffectiveApp {
                    application_id: get(&row, "id")?,
                    name: get(&row, "name")?,
                    active: get::<String>(&row, "lifecycle")? == "active",
                    revision: unsigned(get(&row, "identity_revision")?)?,
                    sources: Vec::new(),
                })
            })
            .collect::<Result<Vec<_>, IdentityError>>()?;
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next = if more {
            items.last().map(|item| item.application_id)
        } else {
            None
        };
        let ids = items
            .iter()
            .map(|item| item.application_id)
            .collect::<Vec<_>>();
        if let Some(ids) = id_list(&ids) {
            let sources = self.identity_rows(
                &format!(
                    "SELECT x.application_id AS entity_id,'direct'::text AS kind,x.application_id::text AS source_id,'直接分配'::text AS label
                     FROM identity_app_assignment x
                     WHERE x.user_id=$1 AND x.target_kind='user' AND x.application_id IN ({ids})
                     UNION ALL
                     SELECT x.application_id,'group'::text,g.id::text,g.name
                     FROM identity_group_member gm JOIN identity_app_assignment x ON x.group_id=gm.group_id AND x.target_kind='group' JOIN identity_user_group g ON g.id=gm.group_id
                     WHERE gm.user_id=$1 AND x.application_id IN ({ids})"
                ),
                vec![user_id.into()],
            ).await?;
            let mut by_app: HashMap<i32, Vec<AccessSource>> = HashMap::new();
            for row in sources {
                let (application_id, source) = source(&row)?;
                by_app.entry(application_id).or_default().push(source);
            }
            for item in &mut items {
                item.sources = by_app.remove(&item.application_id).unwrap_or_default();
            }
        }
        Ok(AccessPage { items, next })
    }

    pub(crate) async fn identity_group_access_meta(
        &self,
        group_id: Uuid,
    ) -> Result<Option<(u64, Vec<i32>)>, IdentityError> {
        let rows = self
            .identity_rows(
                "SELECT revision FROM identity_user_group WHERE id=$1",
                vec![group_id.into()],
            )
            .await?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let revision = unsigned(get(row, "revision")?)?;
        let rows = self
            .identity_rows(
                "SELECT application_id FROM identity_app_assignment WHERE group_id=$1 AND target_kind='group' ORDER BY application_id LIMIT 1001",
                vec![group_id.into()],
            )
            .await?;
        if rows.len() > 1000 {
            return Err(IdentityError::CapacityExceeded);
        }
        let app_ids = rows
            .iter()
            .map(|row| get::<i32>(row, "application_id"))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some((revision, app_ids)))
    }

    pub(crate) async fn identity_group_member_subset(
        &self,
        group_id: Uuid,
        user_ids: &[i32],
    ) -> Result<Vec<i32>, IdentityError> {
        let Some(ids) = id_list(user_ids) else {
            return Ok(Vec::new());
        };
        self.identity_rows(
            &format!(
                "SELECT user_id FROM identity_group_member WHERE group_id=$1 AND user_id IN ({ids}) ORDER BY user_id"
            ),
            vec![group_id.into()],
        )
        .await?
        .iter()
        .map(|row| get::<i32>(row, "user_id"))
        .collect()
    }

    pub(crate) async fn identity_test_user_subset(
        &self,
        environment_id: Uuid,
        user_ids: &[i32],
    ) -> Result<Vec<i32>, IdentityError> {
        let Some(ids) = id_list(user_ids) else {
            return Ok(Vec::new());
        };
        self.identity_rows(
            &format!(
                "SELECT user_id FROM identity_app_test_user WHERE environment_id=$1 AND user_id IN ({ids}) ORDER BY user_id"
            ),
            vec![environment_id.into()],
        )
        .await?
        .iter()
        .map(|row| get::<i32>(row, "user_id"))
        .collect()
    }
}
