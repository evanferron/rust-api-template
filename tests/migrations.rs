//! Migrations lancées en parallèle, comme au démarrage simultané de plusieurs instances.
//!
//! Fichier de test séparé : il vide la base de test, ce qui gênerait les tests qui tournent
//! en parallèle dans le même binaire (cargo exécute les binaires de test l'un après l'autre).
//!
//! Requiert `DATABASE_TEST_URL`.

#[allow(dead_code)] // seul `test_db_url` est utilisé ici
mod common;

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_migrations_are_serialized() {
    let url = common::test_db_url();

    // Sans verrou, plusieurs revert + run simultanés se marchent dessus
    // (tables supprimées ou créées deux fois, historique des migrations en double).
    let tasks: Vec<_> = (0..4)
        .map(|_| {
            let url = url.clone();
            tokio::spawn(async move {
                api::db::reset_database(&url)
                    .await
                    .map_err(|e| e.to_string())
            })
        })
        .collect(); // toutes les tâches sont lancées avant d'en attendre une

    for task in tasks {
        task.await
            .expect("task panicked")
            .expect("reset_database failed");
    }

    // Puis un démarrage normal : plus rien à appliquer
    api::db::run_migrations(&url)
        .await
        .expect("run_migrations failed");
}
