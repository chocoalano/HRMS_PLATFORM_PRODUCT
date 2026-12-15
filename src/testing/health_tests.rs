use crate::testing::fixtures as common;

use common::create;
use laravel::testing::prelude::*;

#[laravel::test(app = create)]
async fn health_check_responds(app: Application) {
    app.get("/up").await.assert_ok();
}
