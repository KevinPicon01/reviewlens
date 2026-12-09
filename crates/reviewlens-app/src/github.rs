//! Puerto hacia GitHub para publicar. Implementado por `gh`; simulado en pruebas.

use std::future::Future;

use reviewlens_core::ParentPr;
use reviewlens_core::RemoteComment;
use reviewlens_core::{AppError, GhAccount, InboxItem, InboxScope, PrRef, RemoteReview};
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

/// Origen de la bandeja: cuentas de gh y busqueda por alcance.
pub trait InboxSource {
    fn accounts(&self) -> impl Future<Output = Result<Vec<GhAccount>, AppError>> + Send;
    fn search(
        &self,
        account: &GhAccount,
        scope: InboxScope,
    ) -> impl Future<Output = Result<Vec<InboxItem>, AppError>> + Send;
}

impl InboxSource for Gh {
    async fn accounts(&self) -> Result<Vec<GhAccount>, AppError> {
        Gh::accounts(self).await
    }

    async fn search(
        &self,
        account: &GhAccount,
        scope: InboxScope,
    ) -> Result<Vec<InboxItem>, AppError> {
        if account.active {
            self.search_prs(scope).await
        } else {
            self.clone()
                .with_account(&account.login)?
                .search_prs(scope)
                .await
        }
    }
}

/// Hilos de revision existentes en GitHub.
pub trait ThreadSource {
    fn list_review_comments(
        &self,
        pr: &PrRef,
    ) -> impl Future<Output = Result<Vec<RemoteComment>, AppError>> + Send;
    fn reply_comment(
        &self,
        pr: &PrRef,
        comment_id: u64,
        body: &str,
    ) -> impl Future<Output = Result<RemoteComment, AppError>> + Send;
    /// Publica un comentario individual con el payload exacto confirmado.
    fn post_comment(
        &self,
        pr: &PrRef,
        payload: &str,
    ) -> impl Future<Output = Result<RemoteComment, AppError>> + Send;
}

impl ThreadSource for Gh {
    async fn list_review_comments(&self, pr: &PrRef) -> Result<Vec<RemoteComment>, AppError> {
        Gh::list_review_comments(self, pr).await
    }

    async fn reply_comment(
        &self,
        pr: &PrRef,
        comment_id: u64,
        body: &str,
    ) -> Result<RemoteComment, AppError> {
        Gh::reply_comment(self, pr, comment_id, body).await
    }

    async fn post_comment(&self, pr: &PrRef, payload: &str) -> Result<RemoteComment, AppError> {
        Gh::post_comment(self, pr, payload).await
    }
}

/// PRs abiertos por rama head, para detectar dependencias.
pub trait StackSource {
    fn prs_with_head(
        &self,
        pr: &PrRef,
        branch: &str,
    ) -> impl Future<Output = Result<Vec<ParentPr>, AppError>> + Send;
}

impl StackSource for Gh {
    async fn prs_with_head(&self, pr: &PrRef, branch: &str) -> Result<Vec<ParentPr>, AppError> {
        Gh::prs_with_head(self, pr, branch).await
    }
}
