use std::sync::Arc;

use crate::{
    database::{CatalogDb, categories::CategoriesDb},
    proto::{
        CategoriesPage, CategoryData, CreateCategoryReq, GetCategoriesReq,
        categories_server::Categories,
    },
    services::get_page_last_id,
};
use tonic::{Request, Response, Status, async_trait};

pub struct CategoriesService {
    catalog_db: Arc<CatalogDb>,
}

impl CategoriesService {
    pub fn new(catalog_db: Arc<CatalogDb>) -> Self {
        CategoriesService { catalog_db }
    }
}

#[async_trait]
impl Categories for CategoriesService {
    async fn create_category(
        &self,
        req: Request<CreateCategoryReq>,
    ) -> Result<Response<CategoryData>, Status> {
        let req = req.into_inner();
        match self.catalog_db.create_category(req.name).await {
            Ok(v) => Ok(Response::new(CategoryData::from(v))),
            Err(e) => Err(Status::from_error(Box::new(e))),
        }
    }

    async fn get_categories(
        &self,
        req: Request<GetCategoriesReq>,
    ) -> Result<Response<CategoriesPage>, Status> {
        let req = req.into_inner();
        let categories = self
            .catalog_db
            .get_categories(&req.search_token, req.last_id, req.limit)
            .await
            .map_err(|_| Status::internal("failed to get categories"))?;
        let last_id =
            get_page_last_id(categories.len(), req.limit, categories.last().map(|v| v.id));
        let categories = categories.into_iter().map(CategoryData::from).collect();

        Ok(Response::new(CategoriesPage {
            categories,
            last_id,
        }))
    }
}
