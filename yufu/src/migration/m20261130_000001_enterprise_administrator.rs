//! Explicit superadmin delegation is the only non-built-in administrator source.
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "CREATE TABLE identity_enterprise_administrator (
                    user_id INTEGER PRIMARY KEY REFERENCES \"user\"(id) ON DELETE CASCADE,
                    granted_by INTEGER REFERENCES \"user\"(id) ON DELETE SET NULL,
                    created_at BIGINT NOT NULL
                );",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared("DROP TABLE IF EXISTS identity_enterprise_administrator;")
            .await?;
        Ok(())
    }
}
