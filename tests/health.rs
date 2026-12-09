use laravel::testing::prelude::*;

#[laravel::test]
async fn health_check_responds(app: Application) {
    app.get("/up").await.assert_ok();
}
