//! Puerto hacia GitHub para publicar. Implementado por `gh`; simulado en pruebas.

use std::future::Future;

use reviewlens_core::{AppError, PrRef, RemoteReview};
use reviewlens_github::Gh;

pub trait GitHub {
    fn account(&self) -> impl Future<Output = Result<String, AppError>> + Send;
    fn head_sha(&self, pr: &PrRef) -> impl Future<Output = Result<String, AppError>> + Send;
    fn post_review(
        &self,
        pr: &PrRef,
        payload: &str,
    ) -> impl Future<Output = Result<RemoteReview, AppError>> + Send;
    fn list_reviews(
        &self,
        pr: &PrRef,
    ) -> impl Future<Output = Result<Vec<RemoteReview>, AppError>> + Send;
}

impl GitHub for Gh {
    async fn account(&self) -> Result<String, AppError> {
        self.active_account().await
    }

    async fn head_sha(&self, pr: &PrRef) -> Result<String, AppError> {
        Ok(self.pr_meta(pr).await?.head_sha)
    }

    async fn post_review(&self, pr: &PrRef, payload: &str) -> Result<RemoteReview, AppError> {
        Gh::post_review(self, pr, payload).await
    }

    async fn list_reviews(&self, pr: &PrRef) -> Result<Vec<RemoteReview>, AppError> {
        Gh::list_reviews(self, pr).await
    }
}
