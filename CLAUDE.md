# georef-api

A self-hosted mirror of the georef API of Argentina. It imports the public bulk files into PostgreSQL with PostGIS
and answers in the response shape of the official API (`https://apis.datos.gob.ar/georef/api`). Other web apps of
the owner call it with an API token and fall back to the official API when this service is down. `README.md` is the
operator guide. `API.md` is the client guide, and `clients/laravel/GeorefService.php` is the client that the
owner's Laravel apps copy. Read both before you change behavior that a client can see.

@AGENTS.md

## Rules that are specific to this project

1. **The framework is a beta (Laravel for Rust 0.3, first released 2026-12-01).** Its API is not in your training
   data. Read the docs that ship with the crate before you use a feature, and never guess from Laravel PHP, Axum or
   sqlx: `node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs` prints the docs folder.
2. **Keep the response shape of the official API.** Clients parse both sources with one parser. Keys stay in
   Spanish (`provincias`, `centroide`, `aplanar`). An extra key or endpoint is fine; a renamed or removed key is
   not. The reference is the official OpenAPI spec and source (`github.com/datosgobar/georef-ar-api`).
   A change that a client can see also changes `API.md`, and `clients/laravel/` when the client is affected.
3. **The schema is a contract between the import and the API** (`database/migrations/2026_12_09_000001_...`).
   Migrations are forward-only: add a new file, never edit one that ran.
4. **Never delete a place or a street.** Georef changes ids between versions and clients store ids. The import sets
   `retired_at` on a row that a new version drops. Lists hide retired rows, a lookup by id returns them.
5. **`doc` is the georef record as it came**, without its geometry. The API serves `doc`. Do not reshape it at
   import time; shape the answer in `src/http/shape.rs`. One field differs in the answer: georef files the streets of
   some cities under a neighbor town, so the import puts the town that holds the street in `census_locality_id` and
   `department_id`, and the view `located_streets` serves `doc` with those names. Read streets from the view.
   The words for the name search are the generated column `words` of `places` and `streets`; the synonyms are in
   the SQL function `search_fold` (migration `2026_12_23_000002`). A new synonym is a new migration that replaces
   the function and runs `UPDATE streets SET name_norm = name_norm`, the same for `places`.
6. **Bind every value.** `db::query!` turns `{name}` into a bound parameter. Allow-list field names and sort
   columns. Nothing from a request goes into SQL text.
7. **Search text goes through `lower(unaccent(...))`**, the same as `name_norm`, in SQL.
8. **Tokens:** the database holds only the SHA-256 hash. The plaintext shows one time, in `token:create`.
   A token can expire (`expires_at`) and can have its own rate limit (`rate_limit_per_minute`: null is the
   default, 0 is no limit). `src/http/middleware.rs` picks the limit. Tokens stay in the database: no JWT.
9. **No overlap lock on the schedule and `CACHE_STORE=memory` are deliberate.** The import command refuses to start
   while another import runs (`imports.status = 'running'`), and the rate limit counters live in the one app
   process. A shared cache store would cost a write for each request.

## Where things are

| Need | File |
|---|---|
| A new list parameter or filter | `src/http/params.rs`, `src/models/entity.rs` |
| The fields of `campos`, the flat form of `aplanar` | `src/http/shape.rs` |
| Address parsing and the position on a block | `src/models/address.rs` |
| Reverse lookup | `src/models/location.rs` |
| Download, retry, upsert, retire | `src/actions/import.rs` |
| Token guard, rate limit | `src/http/guards.rs`, `src/http/middleware.rs`, `src/app.rs` |
| Schedule | `src/console/mod.rs` |
| Laravel client and its test | `clients/laravel/` |

One generic handler (`src/http/handlers/entities.rs`) serves the seven lists. Do not copy it for a new list: add
the list to `src/models/entity.rs`.

## Local environment

- Run commands with `cargo run -- <command>`. On the owner's machine the `laravel` on PATH is the PHP installer;
  the Laravel for Rust CLI is at `~/.laravel/bin/laravel.exe` and is optional.
- Dev database: podman container `georef-postgis`, `postgres://georef:georef@127.0.0.1:54329/georef`, with the full
  georef data loaded. SQL: `podman exec georef-postgis psql -U georef -d georef -c "..."`.
- `cargo test` makes numbered copies of the database, so the database user must be able to create databases and
  the `postgis` extension.
- The machine has podman, not docker. `podman compose` works.
- On Windows with Git Bash: a heredoc collapses backslashes, so write files with an editor tool, and `rm -rf` on a
  project folder can be denied.

## What went wrong before (2026-12-23)

The service was built while the official API was down, from its `master` source. Three things were wrong for two
weeks and no test showed them, because every request answered 200:

- The bulk file of streets has wrong town labels, and the import copied them. A count per town against the
  geometry found it. **Do not trust a field of georef because the import read it well: check the data against
  another signal** (geometry, counts, the live official API).
- The live official API is the `development` branch (v2.0), not `master`. **Read the branch that runs, and probe
  the live API**, before you copy a behavior. Limits: 40 requests per minute, 10,000 per day, a user agent is
  required.
- The name search was a substring match. The official one works on words with synonyms. **A change to search or
  to `/direcciones` needs a comparison with the live API on a sample of real rows**, not only the fixture tests.

`todo.md` lists what is still broken, missing or pending. Add to it when you find or defer something.

## Before you say a change is done

1. `cargo fmt`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test`
4. For a change to search, `/direcciones` or a response shape: ask the live official API the same question for
   at least a few real rows and compare. For a change to the import: count rows per town before and after.
   Then run the checks of "Check after a deploy or an import" in `README.md` on the dev database.
5. For a change to an endpoint: call it on the real data with a token (`cargo run -- token:create dev`, then
   `curl -H "Authorization: Bearer ..." http://127.0.0.1:8000/api/...`), and revoke the token after.
6. For a change to the import: `cargo run -- georef:import --only=provincias --force`.
7. For a change to the client: run `clients/laravel/GeorefServiceTest.php` in a Laravel app (see its README).

## Known gaps

- Usage metrics per token: not built, the owner deferred them.
- Hand-made places (barrios outside Buenos Aires city) and barrio outlines: not built. Georef has no such data.
- No notice when an import fails: the exit code, the log and `GET /api/estado` show it.
- Parity with the live official API (v2.0, the `development` branch of `datosgobar/georef-ar-api`, not `master`)
  was measured on 2026-12-23 for the lists and `/direcciones`. `API.md` lists what differs. Not built: the door
  number of `/ubicacion`, the lists of v2 (`aglomerados`, census tracts, education).
- The fallback of the Laravel client to the official API is tested with fakes only.
- A name search with a wrong letter, when nothing else matches, reads all of `search_terms` for each word: about
  0.25 s. Add a trigram index on `search_terms.word` if those searches get frequent.
