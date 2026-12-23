# Georef API

A self-hosted mirror of the georef API of Argentina (`https://apis.datos.gob.ar/georef/api`): provinces,
departments, localities, streets, address lookup and reverse lookup. It imports the public bulk files of georef into
PostgreSQL with PostGIS and answers in the response shape of the official API. Client apps call it with an API token.

Why it exists: the official API is down at times, has a quota of 10,000 requests per day and gives no warranty of
continuity. A client that calls this service first and the official API second keeps one parser for both.

- Stack: [Laravel for Rust](https://laravel.com/rust/docs) 0.3 (beta), PostgreSQL 17, PostGIS 3.5, `pg_trgm`,
  `unaccent`.
- Data: georef version 13.0.0 at the time of writing. 24 provinces, 529 departments, 4,028 localities, 333,800
  streets, 2,076,269 blocks, 1,166,180 street corners.
- Size: image 145 MB, database 1.5 GB, app memory about 20 to 35 MB at rest.

Writing a client? Read [`API.md`](API.md). A ready Laravel client with a fallback to the official API is in
[`clients/laravel/`](clients/laravel/).

## Start with Docker

The commands work with `podman` in place of `docker`.

```sh
docker build -t georef-api .
docker run --rm georef-api ./georef-api key:generate --show    # prints an APP_KEY
```

Create `.env` next to `docker-compose.yml`:

```ini
APP_KEY=base64:...            # from the command above
DB_PASSWORD=...               # letters and digits only, it is part of a url
APP_URL=https://georef.example.com   # the url that the clients use
```

```sh
docker compose up -d
docker compose exec app ./georef-api georef:import       # about 8 minutes, 3.4 GB of downloads
docker compose exec app ./georef-api token:create my-app # prints the token one time
curl -H "Authorization: Bearer grf_..." "http://localhost:8000/api/provincias?nombre=cordoba"
```

Compose reads only these keys from `.env`, so on a dev machine the same `.env` can also hold the dev settings.
The app container does not read `.env`: its settings come from `docker-compose.yml`.

The containers have fixed names: `georef-db`, `georef-api`, `georef-scheduler`. So one host runs one stack of
this file. The stack has three services: `db` (PostGIS), `app` (runs the migrations, then serves on port 8000) and `scheduler`
(runs the weekly import).

Rules that cost time when you do not know them:

- **`APP_URL` must be the url the clients call.** In production the app answers 400 to a request for another host.
  `/up` is the exception.
- The app listens on `127.0.0.1:8000` of the host. Set `APP_BIND=0.0.0.0:8000` in `.env` to change that, or put a
  reverse proxy in front.
- A new environment variable of the app needs a line under `x-app.environment` in `docker-compose.yml`.
- A host with little memory: `docker build --build-arg CARGO_BUILD_JOBS=1 -t georef-api .` (the build uses about
  4.2 GB with 20 parallel jobs and 1.8 GB with 3).
- Update: `docker compose up -d --build`. With podman, add `--force-recreate`.
- Logs: `docker compose logs -f app scheduler`.

## API tokens

```sh
./georef-api token:create matchemos                  # no expiry, default limit (600 per minute)
./georef-api token:create internal --limit=0         # no expiry, no limit
./georef-api token:create trial --days=30 --limit=60 # expires in 30 days, 60 requests per minute
./georef-api token:list                              # id, name, limit, expiry, created, last used, revoked
./georef-api token:revoke <id>
```

In Docker: `docker compose exec app ./georef-api token:create <name> ...`.

- Every route under `/api` needs `Authorization: Bearer <token>`. A missing, unknown, revoked or expired token gets
  401.
- The token shows one time. The database keeps only its SHA-256 hash, so a lost token cannot be read again: revoke
  it and create a new one. To change the limit or the expiry of a token, do the same.
- `--limit` is requests per minute for that token. Without it the token gets `GEOREF_RATE_LIMIT_PER_MINUTE` (600).
  `--limit=0` means no limit. Past the limit the answer is 429 with `Retry-After`.
- Why tokens in the database and not JWT: a revoke works at once, and there is no signing key to keep. The guard
  costs one indexed lookup per request.
- Give each client app its own token. Keep tokens on the server side: no browser origin can call the API (CORS).
- `last_used_at` changes at most one time per hour for each token.

## Deploy on Dokploy

Use the **Docker Compose** type with this repository. Dokploy clones it, writes the variables of its Environment tab
to `.env` next to `docker-compose.yml`, and runs `docker compose up -d --build` on the server.

1. Create the service: Docker Compose, the repository and branch, compose path `./docker-compose.yml`.
2. Switch on **Isolated Deployments** (Advanced). Other apps on the server can have a service named `db` too.
3. Environment tab:

   ```ini
   APP_KEY=base64:...                    # echo "base64:$(openssl rand -base64 32)"
   DB_PASSWORD=...                       # letters and digits
   APP_URL=https://georef.example.com    # must be the domain below
   APP_BIND=127.0.0.1:18000              # any port that no other app on the server uses
   CARGO_BUILD_JOBS=2                    # on a server with 4 GB of memory or less. 1 for 2 GB
   ```

4. Point the DNS record of the domain to the server **before** the next step, or the certificate is not issued.
5. Domains tab: service `app`, host `georef.example.com`, container port `8000`, HTTPS on, Let's Encrypt.
6. Deploy. The first build takes a few minutes. A domain change needs a new deploy.
7. Terminal of the `georef-api` container (or `docker exec -it georef-api sh` on the server):
   `./georef-api georef:import`, then `./georef-api token:create <client>`.
8. Check: `curl -H "Authorization: Bearer grf_..." https://georef.example.com/api/estado`.

Notes:

- The `db-data` and `storage` volumes stay across deploys. Do not tick "delete volumes" when you delete the service.
- The build runs on the server: the Rust compile needs about 1.8 GB of memory with 3 jobs. On a small server set
  `CARGO_BUILD_JOBS=1`. The image is 145 MB; the server needs about 2 GB of disk for the database and 1.2 GB
  free for an import.
- The health check of `app` must pass, or Traefik does not route to it. It asks `/up` inside the container.
- Traefik passes the original `Host` header, so the host check of `APP_URL` works behind it.

## Import

```sh
./georef-api georef:import                         # all nine datasets
./georef-api georef:import --only=provincias,calles
./georef-api georef:import --force
```

- Source: `https://infra.datos.gob.ar/georef/<dataset>.ndjson` (`GEOREF_BULK_URL`).
- An unchanged file (same `ETag` as the last good import) is a no-op, so a second run takes one second.
- A download retries 5 times with a longer pause each time and resumes a partial file.
- A row that a new georef version no longer has is not deleted. It gets `retired_at`: lists hide it, a lookup by id
  still finds it. Georef changed its id schemes before, and clients store ids.
- Two guards stop a bad file: the record count must match the file's own metadata, and a file with fewer than 90%
  of the current rows is refused.
- The schedule runs the import each Sunday at 04:00 UTC (01:00 in Argentina).
- Georef files the streets of some cities under a neighbor town (all of Olavarría under Recalde). The import of
  `calles` moves a street that does not touch its town to the town that holds it. It reads the towns from
  `localidades_censales`, so import that dataset first.
- The import of a place dataset or of `calles` adds the words of the names to `search_terms`, for the search of
  names with a wrong letter.
- `--force` skips the unchanged check, the 90% guard and the check for a running import.
- A process that dies in the middle leaves an import in state `running`. The next run within 6 hours then needs
  `--force`.
- Files of a failed run stay in `storage/app/georef` so the next run resumes. Delete them to download again.
- Needs about 1.2 GB free in `storage/` during the run.
- `GET /api/estado` shows the version and the time of the last import of each dataset.

## Check after a deploy or an import

Run these with a token. A wrong count means that the data or the search is broken, also when every request
answers 200. The counts are of georef 13.0.0.

```sh
api() { curl -s -G -H "Authorization: Bearer $TOKEN" "$URL/api/$1" "${@:2}"; }

api estado                                                        # every dataset: version and a recent `finalizado`
api calles -d localidad_censal=06595070 -d max=1                  # total 393 (75 means the streets are not moved)
api calles -d localidad_censal=06791050 -d max=1                  # total 864
api calles -d localidad_censal=06791050 -d nombre=avenida         # total 23 (0 means the synonyms are missing)
api calles -d localidad_censal=06595070 --data-urlencode "nombre=general paz"   # 3 streets, one is 56 GRL PAZ
api direcciones -d localidad_censal=06791050 --data-urlencode "direccion=san martin 600"
#   first item: SAN MARTIN, ubicacion -37.3269, -59.1380
api direcciones -d localidad_censal=06595070 --data-urlencode "direccion=56 grl paz 2500"
#   ubicacion -36.8924, -60.3257 (-36.9011 or -36.9057 means that a block with a wide range won)
```

Then clear the cache of each client app (`php artisan cache:clear`): the Laravel client keeps an answer for a day.

When georef publishes a new version, compare a sample with the official API before you trust the counts above
(`todo.md`, "A parity command").

## API

Base path `/api`. The reference for parameters and shapes is the
[official documentation](https://datosgobar.github.io/georef-ar-api/).

| Route | Gives |
|---|---|
| `GET /provincias` | provinces |
| `GET /departamentos` | departments, partidos, comunas |
| `GET /municipios` (also `/gobiernos-locales`) | local governments |
| `GET /localidades-censales` | census localities |
| `GET /asentamientos` | settlements, with hamlets |
| `GET /localidades` | localities. The 48 barrios of Buenos Aires city are here |
| `GET /calles` | streets |
| `GET /direcciones?direccion=` | the position of "street number" or "street A y street B" |
| `GET /ubicacion?lat=&lon=` | the province, department and local government of a point |
| `GET /{list}/{id}/geometria` | not in the official API: the outline as a GeoJSON Feature |
| `GET /estado` | not in the official API: the last import of each dataset |

List parameters: `id`, `nombre`, `provincia`, `departamento`, `municipio`, `localidad_censal` (and `localidad`,
`categoria` for streets), `campos` (`basico`, `estandar`, `completo`, or field names), `aplanar`, `orden` (`id`,
`nombre`), `max` (default 10, up to 5000), `inicio`, `exacto`. A parent filter takes an id or a name.

```
GET /api/localidades?nombre=palermo&aplanar=true
{"localidades":[{"categoria":"Entidad","centroide_lat":-34.581237242,"centroide_lon":-58.421015207,
  "departamento_id":"02098","departamento_nombre":"Comuna 14","id":"0209801001",
  "localidad_censal_id":"02098010","localidad_censal_nombre":"CABA - Comuna 14", ...}],
 "cantidad":1,"total":1,"inicio":0,"parametros":{...}}

GET /api/direcciones?direccion=av santa fe 3253&provincia=02&aplanar=true
{"direcciones":[{"altura_valor":3253,"calle_id":"020980100101740","calle_nombre":"AV SANTA FE",
  "nomenclatura":"AV SANTA FE 3253, Comuna 14, Ciudad Autónoma de Buenos Aires",
  "ubicacion_lat":-34.588468991586204,"ubicacion_lon":-58.41094623337931, ...}], ...}

GET /api/ubicacion?lat=-34.5889&lon=-58.4106
{"ubicacion":{"provincia":{"id":"02",...},"departamento":{"id":"02098","nombre":"Comuna 14"},
  "municipio":{...},"localidad_censal":{...},
  "calle_cercana":{"id":"020980100101740","nombre":"AV SANTA FE","distancia":16.8}, ...}}
```

`/{list}/{id}/geometria` gives a simplified outline (about 100 m). `?completa=true` gives the full geometry.

### Differences from the official API

- Name search ignores case and accents and finds names that contain the text. When nothing contains it, a similar
  name search (`pg_trgm`) runs, so a small typo still matches.
- `/ubicacion` has two more keys: `localidad_censal` and `calle_cercana` (the nearest street within 200 m).
- `/calles` items also have `localidad`.
- Not served: `formato` other than `json`, the `interseccion` parameter, the POST bulk variants.
- `aplanar=false` and `exacto=false` mean false. The official API reads any value as true.
- A text parameter has a limit of 200 characters.
- The address parser is a subset of the official one. `A entre B y C` is read as an address on A.
- Parity with the live official API was not tested: it was down when this was built. The reference was its OpenAPI
  spec and its source.

### Limits of the data

- 75% of the streets in the country have no house-number range. In Buenos Aires city 91% have one. An address on a
  street without a range gives an empty list: use the locality centroid, and let the person correct the pin.
- A street that crosses localities has one row for each locality, each with its own range. In Buenos Aires city a
  street search by `provincia=02` finds all of them; a search by `localidad_censal` finds only that comuna.
- Barrios exist only for Buenos Aires city, as points without an outline. Georef has no barrios for other cities.

## Configuration

| Variable | Default | Use |
|---|---|---|
| `APP_KEY` | none, required | the encryption key (`key:generate --show`) |
| `APP_URL` | `http://localhost:8000` | the url that clients call. Other hosts get 400 in production |
| `DATABASE_URL` | local dev database | PostgreSQL with `postgis`, `pg_trgm`, `unaccent`. The first migration creates the extensions, so the user must be a superuser then |
| `CACHE_STORE` | `memory` | the store of the rate limit counters. The service is one process, so memory is right |
| `GEOREF_RATE_LIMIT_PER_MINUTE` | `600` | requests per minute for a token without its own `--limit`. 0: no limit |
| `CARGO_BUILD_JOBS` | one per cpu | Docker build only: parallel compile jobs. Lower it on a small host |
| `APP_BIND` | `127.0.0.1:8000` | Docker only: the host address of the app port |
| `GEOREF_BULK_URL` | `https://infra.datos.gob.ar/georef` | the folder of the bulk files |
| `SERVER_HOST`, `SERVER_PORT` | `127.0.0.1`, `8000` | the listen address |

## Development

Needs Rust 1.99 or later and a PostgreSQL with PostGIS:

```sh
podman run -d --name georef-postgis -e POSTGRES_USER=georef -e POSTGRES_PASSWORD=georef -e POSTGRES_DB=georef \
  -p 127.0.0.1:54329:5432 docker.io/postgis/postgis:17-3.5-alpine
cp .env.example .env
cargo run -- key:generate
cargo run -- migrate
cargo run -- georef:import --only=provincias,departamentos,localidades   # small datasets, under 2 minutes
cargo run -- token:create dev
cargo run                                                               # serves on 127.0.0.1:8000
```

```sh
cargo test                    # 24 tests. each test gets its own copy of the database
cargo clippy --all-targets
cargo fmt
cargo run -- list             # every console command
```

The Laravel CLI (`laravel migrate`, `laravel dev`) is optional. Every command also runs as `cargo run -- <command>`.

## Data model

| Table | Holds |
|---|---|
| `places` | the six place datasets, told apart by `kind`. `doc` is the georef record, `geom` the full geometry, `outline` a simplified polygon |
| `streets` | streets, with `doc` and line geometry |
| `blocks` | street blocks with number ranges for each side. Address lookup places a number on a block line |
| `intersections` | street corners as points |
| `imports` | one row for each import run of a dataset: version, etag, counts, state |
| `api_tokens` | name, hash, last use, revocation |

`name_norm` is `lower(unaccent(name))` with a trigram index. The API serves `doc`, so the answers keep the shape of
georef.

## Not built yet

- Usage metrics per token.
- Hand-made places (barrios outside Buenos Aires city, gated communities) and barrio outlines.
- A notice when an import fails. Today: the exit code, the log and `GET /api/estado`.
- `formato=csv`, `geojson`, `xml`, `shp`.

## Data license

The data comes from the Servicio de Normalización de Datos Geográficos de Argentina, under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Attribution: "Servicio Georef - argentina.gob.ar/georef".
This service changes the data in two ways: it adds two keys to `/ubicacion` and simplifies outlines. A client that
shows the data must show the attribution.
