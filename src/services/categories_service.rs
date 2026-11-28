use std::sync::Arc;

use crate::{
    database::{CatalogDb, categories::CategoriesDb},
    proto::{
        CategoriesPage, CategoryData, CreateCategoryReq, GetCategoriesReq,
        categories_server::Categories,
    },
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
        let categories_fut =
            self.catalog_db
                .get_categories(&req.search_token, req.page_number, req.page_size);
        let count_fut = self.catalog_db.get_categories_count();

        let futs_res = tokio::try_join!(categories_fut, count_fut,);

        let (categories, total_count) = match futs_res {
            Ok(v) => v,
            Err(e) => return Err(Status::from_error(Box::new(e))),
        };
        let categories = categories.into_iter().map(CategoryData::from).collect();

        Ok(Response::new(CategoriesPage {
            categories,
            total_count,
        }))
    }
}
