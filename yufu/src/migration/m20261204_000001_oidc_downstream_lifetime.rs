//! Downstream OIDC token families outlive the browser SSO session but keep an absolute bound.
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE security_session
                    ADD COLUMN token_expires_at BIGINT
                    CHECK (token_expires_at IS NULL OR token_expires_at > created_at);",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE security_session DROP COLUMN IF EXISTS token_expires_at;",
            )
            .await?;
        Ok(())
    }
}
