# Migrer un projet créé avec l'ancien template

Guide pour mettre à jour un projet créé à partir de l'**ancienne version** du template (jusqu'à septembre 2026,
commit `33a0757`) vers la version actuelle. Il s'adresse au développeur comme à un agent IA qui fait la migration.

Un projet est concerné s'il contient `src/core/`, `src/infra/` et `src/launch/`. Le template actuel range ce code
dans `src/app/`, `src/common/`, `src/config.rs` et `src/db/repository.rs` (voir [`AGENTS.md`](AGENTS.md)).

Les conventions cibles sont décrites dans `AGENTS.md`. Ce guide ne décrit que le **passage** de l'ancienne
version à la nouvelle. En cas de doute, le code du template fait foi.

---

## Stratégie

Les deux versions n'ont pas d'historique Git commun exploitable. On ne fait donc **pas** de `git merge` du template :
on reprend ses fichiers d'infrastructure, puis on porte le code métier du projet dessus.

1. Créer une branche et vérifier que les tests passent **avant** de commencer. Les échecs déjà présents ne doivent
   pas être confondus avec des régressions.
2. Remplacer l'infrastructure (`core`, `infra`, `launch`) par celle du template (étapes 1 à 4). Ne rien modifier
   dans le code métier pendant cette étape.
3. Porter le code du projet, couche par couche : `db/` → services → handlers et routes → tests (étapes 5 à 10).
   **Compiler après chaque couche** : `cargo check --all-targets`.
4. Reprendre CI, Docker et documentation (étapes 11 et 12).
5. Vérifier : `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, démarrage du serveur.
6. Prévenir les clients de l'API (front) : la réponse de plusieurs endpoints change (étape 13).

Faire un commit par étape : en cas de problème, on sait quelle étape l'a introduit.

---

## 1. Fichiers

| Action | Fichiers |
|--------|----------|
| **Supprimer** | `src/core/`, `src/infra/`, `src/launch/`, `src/modules/auth/helpers.rs`, `src/bin/generate.rs` (générateur de module), `.cargo/config.toml`, `.github/copilot-instructions.md`, `docs/IA_CONTEXT.md`, `docs/module_generator.md`, `docs/redis_rate_limiter.md`, `docs/rust_docs.md`, `docs/tests.md`, `.github/workflows/build.yml` / `cd.yml`, `render.yaml`, `migrations/.keep` |
| **Copier depuis le template** | `src/app/`, `src/common/`, `src/config.rs`, `src/db/repository.rs`, `src/modules/health/`, `tests/common/mod.rs`, `tests/health.rs`, `tests/steps/world.rs`, `tests/steps/common_steps.rs`, `.github/` (workflows + `dependabot.yml`), `.gitattributes`, `.dockerignore`, `Dockerfile`, `docker-compose.yml`, `.env.example`, `AGENTS.md`, `CLAUDE.md`, `sonar-project.properties` |
| **Fusionner à la main** | `Cargo.toml`, `src/main.rs`, `src/lib.rs`, `src/db/mod.rs`, `src/modules/{auth,user}/`, `tests/cucumber.rs`, `README.md`, `.env` |
| **Garder tel quel** | migrations du projet, `src/db/schema.rs`, `diesel.toml` du projet (il peut contenir des réglages propres, ex. `diesel::sql_types::SqlType` pour les enums Postgres), modules et fichiers métier, `docs/` propres au projet |

À propos des fichiers copiés :

- **`tests/repository.rs`** n'est **pas** à copier : il teste les tables d'exemple du template (`users` avec email,
  `posts`). On peut s'en inspirer pour tester le repository générique sur les tables du projet.
- **Nom du crate** : les fichiers copiés utilisent le nom du template, `api` (`use api::…` dans `tests/`, binaire
  `server`). Remplacer par le nom du package du projet (ex. `app::`). Ne pas renommer le package.
- **Ne pas copier les exemples du template** : module et migration `post`, table `users` avec
  email / prénom / nom, scénarios `post.feature`. Le projet garde son propre domaine.

---

## 2. `Cargo.toml`

Partir du `Cargo.toml` du template et y rajouter **uniquement** les dépendances propres au projet.

- **`[lib] doctest = false`** et `utoipa-swagger-ui` avec la feature `vendored` : à reprendre tels quels.
- **diesel** : passer de `features = ["postgres", …]` à **`["postgres_backend", …]`**. La feature `postgres` lie
  `libpq` (échecs de build sous Windows) ; avec `postgres_backend`, tout passe par `diesel-async`.
  - **Conséquence** : `diesel::pg::PgConnection`, la connexion synchrone, n'existe plus. Le code synchrone (seeders,
    reset des tests, migrations au démarrage) passe en async avec `diesel_async::AsyncPgConnection` (étape 9).
  - Garder les features propres au projet (ex. `serde_json` pour les colonnes JSONB).
  - `diesel-derive-enum` (feature `postgres`) fonctionne sans `libpq`.
- **diesel-async** : passer en 0.10 avec la feature `migrations`. Les transactions
  `conn.transaction::<_, ApiError, _>(async move |conn| { … })` compilent sans changement.
- **Supprimer** si le projet ne s'en sert plus après migration :
  - `thiserror`, `async-trait` et `dashmap` : plus utilisés par le template ;
  - `anyhow` : souvent seulement utilisé par l'ancienne config ou les seeders ;
  - `reqwest`, `tokio-test` et le `tokio` en dev-dependency : les tests appellent le router directement ;
  - la feature `limit` de `tower-http` : la limite de taille des corps passe par `DefaultBodyLimit`.
- **`[[bin]] generate`** : à supprimer. Les autres binaires du projet (ex. `seed`) sont gardés.

---

## 3. Correspondance des chemins

| Ancien | Nouveau |
|--------|---------|
| `crate::core::errors::{ApiError, ErrorResponse}` | `crate::common::error::{ApiError, ErrorCode, ErrorResponse}` |
| `crate::core::validator::{ValidatedJson, ValidatedPath, ValidatedQuery}` | `crate::common::extract::{…}` (mêmes noms) |
| `crate::core::validator::parse_uuid` | supprimé : `ValidatedPath<UuidParam>` |
| `crate::core::params::UuidParam` | `crate::common::extract::UuidParam` |
| `crate::core::params::PaginationQuery` | `crate::common::pagination::PaginationQuery` |
| `crate::core::repository::{PaginationParams, PaginatedResponse}` | `crate::common::pagination::{…}` (aussi réexportés par `crate::db::repository::prelude`) |
| `crate::core::repository` (traits, macros) | `crate::db::repository` (étape 6) |
| `crate::core::middlewares::auth::require_auth` + `Extension<Claims>` | extracteur `crate::common::extract::AuthUser` |
| `crate::core::middlewares::rate_limit::{rate_limit_by_ip, rate_limit_by_user}` | global (rien à déclarer) + extracteur `AuthRateLimit` sur les routes d'auth |
| `crate::core::logger` | `crate::app::telemetry` (appelé par le serveur) |
| `crate::infra::config::Config` | `crate::config::Config` |
| `crate::infra::state::AppState` | `crate::common::state::AppState` |
| `crate::launch::{Server, router, swagger}` | `crate::app::{server::run, api_router, openapi}` |
| `crate::modules::auth::helpers::{Claims, create_token, verify_token}` | `crate::common::jwt::{…}` |
| `crate::modules::auth::helpers::{hash_password, verify_password}` | `crate::common::password::{…}` |
| `RefreshClaims`, `create_refresh_token`, `verify_refresh_token` | `Claims`, `create_token`, `verify_token` avec `config.jwt.refresh_secret` |
| `crate::db::MIGRATIONS` (si le projet l'a ajouté) | `crate::db::MIGRATIONS` (déjà dans le template) |

---

## 4. Configuration et `.env`

**Variables renommées.** Un ancien nom fait échouer le démarrage avec un message qui donne le nouveau
(`RENAMED_VARS` dans `config.rs`). Mettre à jour `.env`, `.env.example`, `docker-compose.yml`, la CI et la
configuration de déploiement :

| Ancien | Nouveau |
|--------|---------|
| `FRONTEND_URL` | `CORS_ALLOWED_ORIGINS` (liste séparée par des virgules) |
| `DATABASE_ACQUIRE_TIMEOUT` | `DATABASE_ACQUIRE_TIMEOUT_SECS` |
| `DATABASE_IDLE_TIMEOUT` | `DATABASE_IDLE_TIMEOUT_SECS` |
| `DATABASE_MAX_LIFETIME` | `DATABASE_MAX_LIFETIME_SECS` |
| `JWT_EXPIRATION` | `JWT_EXPIRATION_SECS` |
| `JWT_REFRESH_EXPIRATION` | `JWT_REFRESH_EXPIRATION_SECS` |

**Nouvelles variables optionnelles** : `SHUTDOWN_TIMEOUT_SECS`, `REQUEST_TIMEOUT_SECS`, `BODY_LIMIT_BYTES`,
`TRUST_PROXY`, `RATE_LIMIT_RPM`, `RATE_LIMIT_AUTH_RPM`. Elles sont documentées dans `.env.example`.

**`RUST_LOG`** : l'ancien filtre `info,tower_http::trace::on_response=info,tower_http=off` n'est plus nécessaire.
`info` donne une ligne par requête.

**Dans le code :**
- `config.server.environment` est un enum : remplacer `.eq_ignore_ascii_case("production")` par `.is_production()`.
- Les durées de la base sont des `Duration`, et `DATABASE_MAX_CONNECTIONS` un `NonZeroU32`.
- Une variable propre au projet s'ajoute dans `config.rs` (voir `AGENTS.md`, section Configuration).
- `std::env::var` ne se lit plus ailleurs que dans `config.rs`. Exception tolérée : un binaire annexe comme un
  seeder, qui peut aussi appeler `Config::from_env()`.

---

## 5. Erreurs

Le format de réponse passe de `{status, error, message}` à **RFC 9457** :
`application/problem+json` avec `type`, `title`, `status`, `code`, `detail`, `errors`, `request_id`.

`ApiError` n'est plus un enum : c'est un **code** (`ErrorCode`, déclaré dans `error_codes!`) auquel on peut
ajouter un message (`with_detail`).

| Ancien | Nouveau |
|--------|---------|
| `ApiError::Authentication(msg)` | `ErrorCode::Unauthorized` / `InvalidToken` / `TokenExpired` / `InvalidCredentials` |
| `ApiError::Authorization(msg)` | `ApiError::new(ErrorCode::Forbidden).with_detail(msg)` |
| `ApiError::BadRequest(msg)` (données invalides) | règle `validator` sur le DTO → 422 `VALIDATION_FAILED` automatique |
| `ApiError::BadRequest(msg)` (règle métier) | code dédié (ex. `GameAlreadyStarted => (CONFLICT, …)`) ou `ApiError::new(ErrorCode::BadRequest).with_detail(msg)` |
| `ApiError::NotFound(msg)` | code dédié `<Ressource>NotFound` (ex. `GameNotFound`) |
| `ApiError::Conflict(msg)` | code dédié (ex. `PseudoAlreadyUsed`, `GameFull`) ou `ApiError::new(ErrorCode::Conflict).with_detail(msg)` |
| `ApiError::InternalServer(msg)` / `Database(msg)` / `Serialization(e)` | `ApiError::internal(err)` : la cause est loggée, le client reçoit un message générique |
| `ApiError::RateLimitExceeded { … }` | géré par le middleware (429 `RATE_LIMITED` + `Retry-After`) |
| `.map_err(ApiError::from)?` sur `state.pool.get()` ou une requête Diesel | `?` suffit |

**Méthode conseillée pour un projet avec beaucoup d'erreurs :**

1. **Conversion mécanique.** Chaque ancienne variante devient le code générique équivalent, avec le même message :
   `ApiError::new(ErrorCode::Conflict).with_detail("…")`. Le comportement reste identique, au format près.
2. **Codes dédiés.** Créer un code (une ligne dans `error_codes!`) pour chaque erreur que le front doit
   distinguer. C'est le `code` qu'un client doit tester, jamais le message.

Codes d'exemple du template, à adapter :
- `UserNotFound` et `InvalidCurrentPassword` : à garder si le projet a ces cas ;
- `EmailAlreadyUsed` : à renommer selon l'identifiant du projet (ex. `PseudoAlreadyUsed`) ;
- `PostNotFound` : à supprimer.

**À ne plus faire :**
- Mettre une information interne dans un message client. L'ancien `From<DieselError>` renvoyait le message
  Postgres (nom de contrainte, valeurs) ; le nouveau ne le fait plus, ne pas le réintroduire avec `with_detail`.
- Utiliser `.expect()` / `.unwrap()` hors démarrage et tests.

---

## 6. Repository

Les anciennes macros généraient des **méthodes inhérentes** ; elles implémentent maintenant des **traits**.

| Ancien | Nouveau |
|--------|---------|
| `crate::impl_base_repository!(Repo, Model, table, Id)` | identique (implémente `FindAll` + `FindById` + `Delete`) |
| `crate::impl_find_all!` / `impl_find_by_id!` / `impl_delete!` / `impl_exists!` / `impl_count!` / `impl_soft_delete!` | mêmes noms et mêmes arguments |
| `crate::impl_find_paginated!(Repo, Model, table, col)` | `crate::impl_paginate!(Repo, Model, table, col)` |
| `Repo::find_paginated_by_user(conn, user_id, params)` (méthode écrite à la main) | `Repo::find_paginated_by(conn, params, \|\| Box::new(table::user_id.eq(user_id)))` |
| `#[async_trait]` | supprimé (fonctions async natives dans les traits) |

- **Pour appeler une méthode générique**, ajouter `use crate::db::repository::prelude::*;` dans le fichier
  appelant (service, autre repository, seeder). Sans cet import, le compilateur répond « no function or associated
  item named `find_by_id` » : c'est le symptôme attendu.
- `impl_paginate!` trie par la colonne donnée, puis par la clé primaire. La pagination est donc stable.
- **N'implémenter que les capacités utilisées** : une macro par capacité plutôt que `impl_base_repository!` par défaut.

---

## 7. Modules : routes, handlers, services

### Routes (`mod.rs`)

Avant : un `Router` construit à la main, des chemins dupliqués avec `#[utoipa::path]`, et des middlewares par module.
Maintenant : un `OpenApiRouter`, où chemin et méthode viennent de `#[utoipa::path]`.

```rust
// Avant
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/games", get(handler::get_all).post(handler::create))
        .route("/games/{id}", get(handler::get_by_id).put(handler::update).delete(handler::delete))
        .route_layer(from_fn_with_state(state.clone(), rate_limit_by_user))
        .route_layer(from_fn_with_state(state.clone(), require_auth))
        .with_state(state)
}

// Après — un routes!(...) par chemin, sans state ni middleware
pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handler::get_all, handler::create))                     // /games
        .routes(routes!(handler::get_by_id, handler::update, handler::delete))  // /games/{id}
}
```

Puis `.merge(<module>::routes())` dans `api_router()` (`src/app/mod.rs`).

- **Authentification** : plus de `require_auth`. Une route est protégée dès que son handler a un paramètre `AuthUser`.
- **Rate limit** :
  - plus de `rate_limit_by_user` : la limite globale s'applique à toute l'API ;
  - plus de `rate_limit_by_ip` : ajouter `_: AuthRateLimit` en premier paramètre des handlers sensibles
    (register, login, refresh).
- **Routes conditionnelles** (ex. route de debug absente en production) : `routes()` ne reçoit plus la config. La
  route est enregistrée, et le handler la refuse en production :
  ```rust
  if state.config.server.environment.is_production() {
      return Err(ErrorCode::RouteNotFound.into());
  }
  ```

### Handlers

| Ancien | Nouveau |
|--------|---------|
| `#[utoipa::path(get, path = "/api/games", …)]` | `path = "/games"` : **sans `/api`**, le préfixe est ajouté par `nest` |
| `Extension(claims): Extension<Claims>` puis `claims.sub` | `user: AuthUser` puis `user.id` |
| `Extension(_claims): Extension<Claims>` (route protégée sans usage) | `_user: AuthUser` |
| `state.pool.get().await.map_err(ApiError::from)?` | `state.pool.get().await?` |
| `(status = 400, …)` pour les données invalides | `(status = 422, description = "Données invalides (VALIDATION_FAILED)", body = ErrorResponse)` |
| Liste non paginée `Vec<T>` | si la liste peut grandir : `ValidatedQuery<PaginationQuery>` + `params(PaginationQuery)` + `PaginatedResponse<T>` |

- Ordre des paramètres : `_: AuthRateLimit`, `State`, `AuthUser`, `ValidatedPath`, `ValidatedQuery`, `CookieJar`,
  puis `ValidatedJson` en dernier.
- Un `params.rs` propre au module (paramètres de chemin composés, ex. `{id}/players/{player_id}`) se garde.
  Sa struct dérive `Deserialize + Validate` et s'utilise avec `ValidatedPath`.

### Services

- **Vérifications de propriété et d'accès** : à faire dans le service, plus dans le handler. L'ancien `user/handler.rs`
  comparait `claims.sub` à l'id ; c'est maintenant `ensure_self` dans le service.
- **Signature** : `(conn, <utilisateur authentifié>, <id de la ressource>, payload)`.
- **Réponses** : renvoyer des DTO, jamais les modèles Diesel (étape 8).

### OpenAPI

`src/launch/swagger.rs` disparaît : **ne plus lister les `paths(...)` ni les `components(schemas(...))`**.
`utoipa-axum` les collecte depuis `routes!`. Seuls les **tags** (nom + description) sont déclarés, dans
`src/app/openapi.rs`. Ajouter ceux du projet (ex. `games`, `night`) et retirer `posts`.

---

## 8. Modèles et DTO

- **Structs de modèle** (`db/<table>/model.rs`) : retirer `Serialize` / `Deserialize`. Un modèle peut contenir
  des données à ne pas exposer, comme un hash de mot de passe ou une information cachée à un joueur. Chaque réponse
  passe par un DTO avec `impl From<Model> for XxxResponse`.
- **Enums de domaine** (`DbEnum`) partagés entre modèle et DTO : ils peuvent garder
  `Serialize, Deserialize, ToSchema`. Ce sont des valeurs, pas des lignes de table.
- **Dates** : le template utilise `TIMESTAMPTZ` + `chrono::DateTime<Utc>` ; l'ancien, `TIMESTAMP` + `NaiveDateTime`.
  La conversion est **optionnelle**, mais conseillée : les dates sont alors en UTC sans ambiguïté et sérialisées avec
  leur fuseau (`…Z`). Pour convertir :
  - si aucune base partagée n'existe encore, modifier les migrations ;
  - sinon, nouvelle migration, avec un `ALTER` par colonne :
    `ALTER TABLE t ALTER COLUMN c TYPE TIMESTAMPTZ USING c AT TIME ZONE 'UTC';`.

  Puis `diesel migration run` (régénère `schema.rs`) et remplacement de `NaiveDateTime` par `DateTime<Utc>`.
- **Clés primaires** : le template laisse la base générer `id` (`DEFAULT gen_random_uuid()`, sans extension), et
  `New<Model>` n'a pas de champ `id`. C'est optionnel pour un projet existant. Le garder si le service a besoin de
  l'id avant l'insertion, par exemple pour insérer des lignes liées dans la même transaction.

---

## 9. Code synchrone, démarrage et données de référence

Sans `libpq`, il n'y a plus de `PgConnection` synchrone.

**Démarrage.** `launch::Server::run` est remplacé par `app::server::run(config)` (`main.rs` du template).
Il applique les migrations via `db::run_migrations(&url)` et gère l'arrêt propre et les sondes. Pour une action à
faire au démarrage (ex. synchroniser des données de référence), l'ajouter dans `src/app/server.rs` juste après
les migrations :

```rust
db::run_migrations(&config.database.url).await?;
tracing::info!("Migrations applied");

let mut conn = AsyncPgConnection::establish(&config.database.url).await?; // diesel_async::AsyncConnection
let report = crate::seed::seed_reference_data(&mut conn).await?;
tracing::info!(scripts = report.scripts, roles = report.roles, "Reference data synced");
```

**Seeders et scripts.** Passer de `PgConnection` à `AsyncPgConnection` :
- les fonctions deviennent `async` ;
- les requêtes prennent `.await` ;
- importer `diesel_async::RunQueryDsl` au lieu de `diesel::RunQueryDsl` ;
- un binaire annexe utilise `#[tokio::main]` ;
- les migrations s'appliquent avec `api::db::run_migrations(&url).await` (nom du crate du projet).

Le hachage de mot de passe passe par `common::password::hash_password(…).await`. Il refuse les mots de passe
de plus de 71 octets (bcrypt les tronquait sans prévenir) : valider les DTO avec `common::password::validate_password`.
Un compte créé avec un mot de passe plus long ne peut plus se connecter et doit le réinitialiser.

**Sondes.** `GET /api/health` est remplacé par `GET /api/health/live` (process vivant) et `GET /api/health/ready`
(base joignable, 503 pendant l'arrêt). Mettre à jour Docker, l'orchestrateur et le monitoring.

---

## 10. Tests

- **Helpers** : `tests/common/mod.rs` du template fournit `get_test_app`, `test_state`, `test_pool`, `test_config`,
  `test_db_url` et `reset_db`. Le router de test est construit par `build_app`, exactement comme en production.
  - Les helpers propres au projet sont à rajouter dans ce fichier, en async.
  - Un fichier de `tests/` qui n'utilise qu'une partie des helpers déclare `#[allow(dead_code)] mod common;`.
- **Runner Cucumber** : utiliser `run_and_exit` + `fail_on_skipped`, comme dans `tests/cucumber.rs`.
  - Avec l'ancien `.run(...)`, **un scénario en échec laissait le process sortir avec le code 0** : la CI passait
    au vert malgré des tests cassés. Après la migration, des échecs jusque-là invisibles peuvent apparaître.
  - Un step sans implémentation fait maintenant échouer le run.
- **Un seul `World`** (`ApiWorld`) et des steps communs (`common_steps.rs`) remplacent un `World` par feature. On
  peut garder plusieurs `World` le temps de la migration, mais chaque feature doit être couverte par
  `run_and_exit`.
- **Enums Postgres et reset de base.** Le `reset_db` du template annule puis rejoue toutes les migrations. Cela
  recrée les types enum avec de **nouveaux OID**, alors que les connexions du pool de test gardent les anciens en
  cache (erreurs 500). Un projet qui a des enums Postgres garde un nettoyage par `TRUNCATE … CASCADE` entre les
  scénarios, réécrit en async :
  ```rust
  // use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl};
  pub async fn clean_db() {
      let mut conn = AsyncPgConnection::establish(&test_db_url()).await.unwrap();
      diesel::sql_query("TRUNCATE users, games CASCADE").execute(&mut conn).await.unwrap();
  }
  ```
  Dans ce cas, `reset_db` (migrations + données de référence) n'est appelé qu'une fois, au début du run.
- **`.cargo/config.toml` (`test-threads = 1`)** est supprimé : `cargo test` fonctionne directement. Cucumber reste
  séquentiel via `max_concurrent_scenarios(1)`, et les tests de `tests/*.rs` qui touchent la base utilisent des
  transactions de test (voir le template).
- **Statuts attendus** : les données invalides renvoient **422** et non plus 400. Les erreurs se vérifient sur
  `code`, ex. `| code | VALIDATION_FAILED |`, et non plus sur `error`.

---

## 11. CI, Docker, Dependabot

- Remplacer `.github/workflows/` par ceux du template : `ci.yml` bloquant (fmt, clippy, tests + couverture, MSRV,
  build Docker) et `security-audit.yml` non bloquant. Ajouter `.github/dependabot.yml`.
  - La CI tourne sur les PR et sur `main` ; adapter si la branche principale porte un autre nom.
  - Le déploiement (ancien `cd.yml`, `render.yaml`) n'est plus fourni : le recréer à part si le projet en a besoin.
- `Dockerfile` : image sans `libpq`, utilisateur non root, `HEALTHCHECK` sur `/api/health/live`, migrations
  embarquées. Adapter le nom du binaire si le projet en a plusieurs, et vérifier que les fichiers lus à l'exécution
  (s'il y en a) sont copiés. Des données embarquées par `include_str!` n'ont rien à copier.
- `.gitattributes` force les fins de ligne LF. Sous Windows, après l'avoir ajouté, normaliser une fois :
  `git add --renormalize . && git commit -m "normalize line endings"`. Faire ce commit **seul** : son diff touche
  tous les fichiers.
- `sonar-project.properties` : adapter `sonar.projectKey` et `sonar.organization`, ainsi que les badges du README.

---

## 12. Documentation et contexte IA

- `AGENTS.md` du template remplace `docs/IA_CONTEXT.md`, `.github/copilot-instructions.md`, `docs/tests.md` et
  `docs/module_generator.md`. `CLAUDE.md` ne contient que `@AGENTS.md`.
- Le contexte propre au projet va dans une section **« Projet »** en tête d'`AGENTS.md` :
  - domaine et règles métier ;
  - documents à lire (ex. `docs/PRODUCT.md`) ;
  - règles du projet (ex. filtrage des informations cachées, style des enums Postgres) ;
  - commandes en plus (seeder…).

  Ne pas dupliquer ce que la partie template d'`AGENTS.md` dit déjà. Supprimer les mentions périmées : `generate`,
  `Extension<Claims>`, `launch/swagger.rs`, `docker-compose`, `--test-threads=1`.
- `README.md` : partir de celui du template et y reporter la présentation et les commandes du projet.

---

## 13. Changements visibles par les clients de l'API

À communiquer au front avant de déployer :

| Sujet | Avant | Après |
|-------|-------|-------|
| Corps d'erreur | `{ status, error, message }` | `{ type, title, status, code, detail, errors?, request_id }` (`application/problem+json`) |
| Données invalides | 400 `BAD_REQUEST` | 422 `VALIDATION_FAILED`, détail par champ dans `errors` |
| JSON mal formé / mauvais `Content-Type` | 400 | 400 `MALFORMED_JSON` / 415 `UNSUPPORTED_MEDIA_TYPE` |
| Route ou méthode inconnue | réponse vide | 404 `ROUTE_NOT_FOUND` / 405 `METHOD_NOT_ALLOWED` en JSON |
| Trop de requêtes | 429 `RATE_LIMIT_EXCEEDED` | 429 `RATE_LIMITED` + en-tête `Retry-After` |
| Santé | `GET /api/health` | `GET /api/health/live` et `GET /api/health/ready` |
| `GET /api/users` | tableau | réponse paginée `{ data, total, page, per_page, total_pages }` (si le module user du template est repris) |
| `POST /api/auth/register` | `UserResponse` | `RegisterResponse` (sans `updated_at`) |
| `POST /api/auth/login` / `refresh` | `LoginResponse` / `RefreshResponse` | `TokenResponse` (mêmes champs : `access_token`, `expires_in`, `token_type`) |
| Traçabilité | — | en-tête `x-request-id` sur chaque réponse (lisible en CORS) |

Côté front, tester `code` plutôt que le statut ou le message pour identifier une erreur.

---

## 14. Vérification finale

- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` et `cargo test` passent.
- [ ] Aucune référence restante :
  ```bash
  grep -rnE "core::|infra::|launch::|Extension<Claims>|parse_uuid|async_trait|ApiError::(Authentication|Authorization|InternalServer|Database)|path = \"/api/|PgConnection::establish" src tests
  ```
  `PgConnection::establish` ne doit plus apparaître que sous la forme `AsyncPgConnection::establish`.
- [ ] Chaque ancien nom de variable de durée est passé en `_SECS` dans `.env`, `.env.example`, `docker-compose.yml`,
  la CI et la configuration de déploiement. Le serveur refuse de démarrer sinon, ce qui le rend facile à vérifier.
- [ ] Le serveur démarre, `/swagger-ui` liste tous les endpoints du projet, `/api/health/ready` renvoie 200.
- [ ] `docker compose --profile app up --build` démarre.
- [ ] `AGENTS.md` contient la section « Projet » et plus aucune mention de l'ancienne architecture.
- [ ] Le front est prévenu des changements de l'étape 13.
