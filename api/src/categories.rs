//! The categories feeds are grouped into and their HTTP handlers.
//!
//! Categories have no nesting, and their order is stored as a `REAL` position
//! that is maintained by fractional indexing: the database layer derives a
//! position from the category's neighbours and only renumbers the list when
//! their positions leave no gap.

use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    db::Db,
    error::{ErrorBody, Result},
};

/// The identifier of the category feeds belong to when they have no category of
/// their own. The initial migration creates it, and it can never be deleted.
pub(crate) const UNCATEGORIZED_ID: i64 = 0;

/// A category, at the position it is shown in.
#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub(crate) struct Category {
    pub id: i64,
    pub name: String,
    pub position: f64,
}

/// The body of `POST /api/categories`. The new category goes to the bottom.
#[derive(Deserialize, ToSchema)]
pub(crate) struct CreateCategory {
    pub name: String,
}

/// The body of `PATCH /api/categories/{id}`. Omitted fields are left alone.
#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateCategory {
    pub name: Option<String>,
    /// Zero-based index in the list with this category removed; indexes past
    /// the end append. The response carries the resulting `Category.position`.
    pub index: Option<i64>,
}

#[utoipa::path(
    get,
    path = "/api/categories",
    operation_id = "listCategories",
    responses(
        (status = 200, description = "Every category, in display order", body = Vec<Category>)
    )
)]
pub(crate) async fn list(State(database): State<Arc<Db>>) -> Result<Json<Vec<Category>>> {
    Ok(Json(database.list_categories().await?))
}

#[utoipa::path(
    post,
    path = "/api/categories",
    operation_id = "createCategory",
    request_body = CreateCategory,
    responses(
        (status = 201, description = "Category created", body = Category),
        (status = 400, description = "The name is empty", body = ErrorBody),
        (status = 409, description = "A category with that name already exists", body = ErrorBody)
    )
)]
pub(crate) async fn create(
    State(database): State<Arc<Db>>,
    Json(category): Json<CreateCategory>,
) -> Result<(StatusCode, Json<Category>)> {
    let category = database.create_category(&category.name).await?;
    Ok((StatusCode::CREATED, Json(category)))
}

#[utoipa::path(
    patch,
    path = "/api/categories/{id}",
    operation_id = "updateCategory",
    params(("id" = i64, Path, description = "Identifier of the category to update")),
    request_body = UpdateCategory,
    responses(
        (status = 200, description = "Category updated", body = Category),
        (status = 400, description = "The name is empty", body = ErrorBody),
        (status = 404, description = "No category has that identifier", body = ErrorBody),
        (status = 409, description = "A category with that name already exists", body = ErrorBody)
    )
)]
pub(crate) async fn update(
    State(database): State<Arc<Db>>,
    Path(id): Path<i64>,
    Json(update): Json<UpdateCategory>,
) -> Result<Json<Category>> {
    let category = database
        .update_category(id, update.name.as_deref(), update.index)
        .await?;
    Ok(Json(category))
}

#[utoipa::path(
    delete,
    path = "/api/categories/{id}",
    operation_id = "deleteCategory",
    params(("id" = i64, Path, description = "Identifier of the category to delete")),
    responses(
        (status = 204, description = "Category deleted"),
        (status = 404, description = "No category has that identifier", body = ErrorBody),
        (status = 409, description = "The Uncategorized category cannot be deleted", body = ErrorBody)
    )
)]
pub(crate) async fn delete(
    State(database): State<Arc<Db>>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    database.delete_category(id).await?;
    Ok(StatusCode::NO_CONTENT)
}
