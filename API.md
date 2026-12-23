# Georef API: client guide

This guide is for a developer or an AI agent that writes a client for this service. A ready client for Laravel is in
`clients/laravel/` (see the last section). For running the service, read `README.md`.

## The contract in five lines

1. Base url: `<APP_URL>/api`. Every request is `GET` and needs `Authorization: Bearer <token>`.
2. Paths, parameters and response keys are the same as the official georef API
   (`https://apis.datos.gob.ar/georef/api`, docs at `https://datosgobar.github.io/georef-ar-api/`).
3. So a client can send the same request to the official API when this service does not answer, and parse both
   answers with one parser. Two endpoints exist only here: `/{list}/{id}/geometria` and `/estado`.
4. Ids are georef ids (strings with leading zeros: `"02"`, `"06805"`). Store them as strings, never as numbers.
5. Keys are in Spanish and stay stable. New keys can appear; a client must ignore keys it does not know.

## Authentication and limits

| Status | When | Body |
|---|---|---|
| 401 | no token, or an unknown, revoked or expired token | `{"message":"Unauthenticated."}` |
| 429 | the token passed its requests per minute (600 by default; each token can have its own limit or none) | `Retry-After` header |
| 400 | a bad parameter | `{"errores":[...]}`, see below |
| 404 | `/geometria` of an unknown id, or an unknown path | `{"message":"Not Found"}` |
| 5xx, timeout | the service is down | use the official API |

A throttled response carries `X-RateLimit-Limit` and `X-RateLimit-Remaining`. A token without a limit has no such
headers.

Tokens are for server-side code only. The service allows no browser origin (CORS), so a browser cannot call it.
Put the call behind a route of your own app.

## Endpoints

### Lists

| Path | Response key | Holds |
|---|---|---|
| `/provincias` | `provincias` | 24 provinces |
| `/departamentos` | `departamentos` | 529 departments, partidos and comunas |
| `/municipios` | `municipios` | 2,280 local governments (alias `/gobiernos-locales` here only) |
| `/localidades-censales` | `localidades_censales` | 4,023 census localities. Streets belong to these |
| `/asentamientos` | `asentamientos` | 14,466 settlements, hamlets included |
| `/localidades` | `localidades` | 4,028 localities. The 48 barrios of Buenos Aires city are here (category `Entidad`) |
| `/calles` | `calles` | 333,800 streets, one row for each street in each locality |

Parameters (all optional):

| Parameter | Meaning |
|---|---|
| `id` | one id or a list separated by commas. A query by id also finds retired rows |
| `nombre` | text search. Case, accents, word order and stop words (`de`, `la`) do not matter, and a short form is its word: `avenida` finds `AV`, `general` finds `GRL` and `GRAL`. `exacto` makes it an exact match |
| `provincia`, `departamento`, `municipio`, `localidad_censal` | parent filter, an id or a name. Which ones a list accepts follows the official API |
| `localidad`, `categoria` | `/calles` only. `categoria`: `CALLE`, `AV`, `PASAJE`, `RUTA`, `AUT`, `BV` |
| `campos` | `basico`, `estandar` (default), `completo`, or field names separated by commas: `id,nombre,provincia.nombre` |
| `aplanar` | `true` turns `{"provincia":{"id":"02"}}` into `{"provincia_id":"02"}` |
| `orden` | `id` or `nombre` |
| `max` | 1 to 5000, default 10 |
| `inicio` | offset, `max + inicio` up to 10000 |
| `exacto` | `true` for an exact name match |

Envelope:

```json
{"provincias": [ ... ], "cantidad": 1, "total": 1, "inicio": 0, "parametros": {"nombre": "cordoba"}}
```

`cantidad` is the number of items in this page, `total` the number of matches.

Examples:

```
GET /api/localidades?nombre=palermo&provincia=02&aplanar=true
{"localidades":[{"categoria":"Entidad","centroide_lat":-34.581237242,"centroide_lon":-58.421015207,
  "departamento_id":"02098","departamento_nombre":"Comuna 14","id":"0209801001",
  "localidad_censal_id":"02098010","localidad_censal_nombre":"CABA - Comuna 14",
  "municipio_id":"022098","municipio_nombre":"Comuna 14","nombre":"Palermo",
  "provincia_id":"02","provincia_nombre":"Ciudad Autónoma de Buenos Aires"}],
 "cantidad":1,"total":1,"inicio":0,"parametros":{...}}

GET /api/departamentos?provincia=06&nombre=tigre
{"departamentos":[{"centroide":{"lat":-34.382019908,"lon":-58.588173873},"id":"06805","nombre":"Tigre",
  "provincia":{"id":"06","nombre":"Buenos Aires"}}],"cantidad":1,"total":1,"inicio":0,"parametros":{...}}

GET /api/calles?localidad_censal=02098010&nombre=santa fe&campos=basico
{"calles":[{"id":"020980100101740","nombre":"AV SANTA FE"}],"cantidad":1,"total":1,"inicio":0,...}
```

A full street item:

```json
{"id":"020070100501695","nombre":"AV RIVADAVIA","categoria":"AV",
 "altura":{"inicio":{"derecha":301,"izquierda":302},"fin":{"derecha":1799,"izquierda":1800}},
 "provincia":{"id":"02","nombre":"Ciudad Autónoma de Buenos Aires"},
 "departamento":{"id":"02007","nombre":"Comuna 1"},
 "localidad_censal":{"id":"02007010","nombre":"CABA - Comuna 1"},
 "localidad":{"id":"0200701005","nombre":"San Nicolás"},
 "nomenclatura":"AV RIVADAVIA, Comuna 1, Ciudad Autónoma de Buenos Aires"}
```

`localidad` on a street is not in the official API. An `altura` of all zeros means the street has no number range.

### `/direcciones`: address to point

Parameters: `direccion` (required), the filters `provincia`, `departamento`, `localidad_censal`, `localidad`, and
`max`, `inicio`, `campos`, `aplanar`.

`direccion` forms that work: `av santa fe 3253`, `Av. Santa Fe 3253 piso 4`, `corrientes y callao` (a corner).
Do not put the city in the text: send it as a filter. That is also the rule of the official API.

```
GET /api/direcciones?direccion=av santa fe 3253&localidad_censal=02098010
{"direcciones":[{
   "altura":{"valor":3253,"unidad":null},
   "calle":{"id":"020980100101740","nombre":"AV SANTA FE","categoria":"AV"},
   "calle_cruce_1":{"id":null,"nombre":null,"categoria":null},
   "calle_cruce_2":{"id":null,"nombre":null,"categoria":null},
   "piso":null,
   "nomenclatura":"AV SANTA FE 3253, Palermo, Comuna 14, Ciudad Autónoma de Buenos Aires",
   "ubicacion":{"lat":-34.588468991586204,"lon":-58.41094623337931},
   "provincia":{...},"departamento":{...},"localidad_censal":{...},"localidad":{...}}],
 "cantidad":1,"total":1,"inicio":0,"parametros":{...}}
```

- The list has one item for each street that matches the name, best name first, as the live official API gives.
- The point comes from the block whose number range holds the number, interpolated along the block line.
- When no block of a street holds the number (75% of the streets in the country have no ranges), the item has
  `"ubicacion":{"lat":null,"lon":null}`. **Check it before you use the point.** Fall back to the street (`/calles`
  by id) or the locality centroid, and let the person move the pin. With `exacto=true` such a street is left out.
- A street name can match more than one street, and georef can have one street in pieces with the same name and
  different ids. Narrow the search with `localidad_censal` when you know it. Of the streets with one name, those
  with a point come first.
- A street name can hold a number of its own: `C 63 - ARENALES 1175` and `D ZERPA (13) 175` read the last number
  as the door number.

### `/ubicacion`: point to places

```
GET /api/ubicacion?lat=-34.5889&lon=-58.4106
{"ubicacion":{"lat":-34.5889,"lon":-58.4106,
   "provincia":{"id":"02","nombre":"Ciudad Autónoma de Buenos Aires"},
   "departamento":{"id":"02098","nombre":"Comuna 14"},
   "municipio":{"id":"022098","nombre":"Comuna 14"},
   "localidad_censal":{"id":"02098010","nombre":"CABA - Comuna 14"},
   "calle_cercana":{"id":"020980100101740","nombre":"AV SANTA FE","distancia":16.8}},
 "parametros":{"lat":-34.5889,"lon":-58.4106}}
```

- `localidad_censal` and `calle_cercana` exist only here. `calle_cercana` is the nearest street within 200 m,
  `distancia` in meters, or `null`.
- A point outside Argentina gives `null` ids, not an error.
- It does not give the barrio. To find the barrio of a point in Buenos Aires city, keep the barrio outlines in your
  app (georef has no barrio outlines).

### `/{list}/{id}/geometria` (only here)

```
GET /api/localidades-censales/02098010/geometria
{"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[-58.4229,-34.5977], ...]]},"properties":{...}}
```

- `{list}` is a path from the list table: `provincias`, `departamentos`, `municipios`, `localidades-censales`,
  `asentamientos`, `localidades`, `calles`.
- Default: a simplified outline (about 100 m), small enough for a map. `?completa=true` gives the full geometry,
  which can be megabytes for a province.
- Points (`asentamientos`, `localidades`) and street lines come back as they are.
- Use it to draw a department or a census locality on MapLibre or Leaflet. Cache the answer: outlines change only
  with a new georef version.

### `/estado` (only here)

```json
{"datasets":[{"dataset":"calles","version":"13.0.0","registros":333800,"finalizado":"2026-12-09T17:08:53Z"}, ...]}
```

A health check for the data. An empty `datasets` list means no import ran yet.

## Errors

```json
{"errores":[{"nombre_parametro":"max","codigo_interno":1001,
  "mensaje":"El número debe ser menor o igual que 5000.","ubicacion":"querystring"}]}
```

An unknown parameter is an error (code 1000) with the accepted names under `ayuda`. A 400 is a bug in the client:
do not send the same request to the official API, it gives the same error.

## Rules for a good client

1. **Call this service first, the official API second.** Send the official API the same path and query. Do not
   send `/geometria` or `/estado` to it: they do not exist there.
2. **Mark this service as down for about a minute** after a timeout or a 5xx, so each request does not wait for a
   timeout. A 401 means a wrong token: log it, use the fallback, and fix the config.
3. **Send a `User-Agent`** to the official API. Its firewall refuses requests without one.
4. **Cache answers** for a day or more. The data changes about once a year. Never cache a failure.
5. **Short timeouts**: 3 to 5 seconds. The official API is slow at times.
6. **Store the georef id and the name** with your record (`province_id`, `department_id`, `census_locality_id`,
   `street_id`), so a page can show the name without a call. Georef changes ids between versions: a stored id still
   resolves here (retired rows answer a query by `id`).
7. **Keep a local table** of the places your app filters and joins on (for example the localities of one province).
   Filters and joins cannot cross HTTP.
8. **Show the attribution** where the data appears: "Fuente: Servicio Georef - argentina.gob.ar/georef" (CC BY 4.0).

## Differences from the official API

Compared with the live official API (v2.0) on 2026-12-23: `/calles` and `/direcciones` give the same fields and
values for the same street, and a name search finds what the official one finds. What differs:

- `localidad_censal` and `calle_cercana` on `/ubicacion`, the two extra endpoints. The official `/ubicacion` gives
  `calle` with a door number and a `nomenclatura`; this service does not.
- The official API names the local government `gobierno_local` where its first version said `municipio`. A record
  here has both keys with the same value.
- Name search also finds names that contain the text ("san mar" finds SAN MARTIN, the official API finds nothing).
  Names with a wrong letter come only when nothing else matches; the official API adds them to every answer.
- `/direcciones` puts a number on the block of its parity with the shortest range. Georef has blocks with a range
  that is too wide (0 to 3999) and the official API can take one of those, 1 km or more from the door. In a test of
  60 addresses the first item was the right block in 56 here and in 44 there.
- `total` of `/direcciones` is the count of streets. The official API counts blocks.
- The official API has lists that this service does not have: `aglomerados`, `fracciones-censales`,
  `radios-censales`, the education lists.
- `localidad_censal` and `departamento` of a street are the town that holds it. The official API files the streets of
  some cities under a neighbor town (Olavarría under Recalde), so there the same filter gives other streets. The first
  8 digits of a street id can be another town: do not read the town from the id.
- Only `formato=json`. No POST bulk variant, no `interseccion` parameter.
- `aplanar=false` means false (the official API reads any value as true).
- Text parameters have a limit of 200 characters.

## Gotchas of the data

The service returns the data of georef. Some of it is wrong or incomplete at the source. A client that follows
these rules works in every town.

1. **Check `ubicacion` before you use it.** `/direcciones` lists every street that matches the name. A street
   without a block for the number has `"ubicacion":{"lat":null,"lon":null}`. That is 3 of 4 streets in the country.
2. **Take the item of the street that the person picked**, by `calle.id`, then by name. Do not take the first item
   blindly: the first one can be another street with a similar name.
3. **Of the items with the same name, take one that has a place.** Georef has one street in pieces with the same
   name and different ids. The piece that the person picked can be the one without numbers.
4. **Fall back in steps:** the point of the address, then a point on the street (`/calles/{id}/geometria`), then
   the centroid of the town. Then let the person move the pin, and keep what they chose.
5. **Never read the town of a street from its id.** The first 8 digits can be a neighbor town. Use the
   `localidad_censal` of the record, and filter lists with the `localidad_censal` parameter.
6. **Send the name of the street as the list gave it**, with its number code: `C 253 - SAN MARTIN 2500`. Do not
   cut the code.
7. **Send the town as a filter**, not in the text of `direccion`.
8. **Leave out the unnamed streets in a picker**: 40% of the rows are `CALLE SN`, `CALLE S N` or `SIN NOMBRE`. Show
   each name one time.
9. **Let the person type a street that the list does not have.** New streets and small towns are missing.
10. **The fallback is not the same data.** The official API files the streets of some towns under a neighbor (see
    "Differences"). When this service is down, a list of streets for those towns comes back wrong or short.
11. **Clear the cache of the client after a change of this service.** The Laravel client keeps an answer for a day.

## Laravel client

`clients/laravel/GeorefService.php` is one class with no dependency beyond Laravel. Copy it into a project:

1. Copy the file to `app/Services/GeorefService.php`.
2. Add to `config/services.php`:

   ```php
   'georef' => [
       'url' => env('GEOREF_URL'),                 // https://georef.example.com/api
       'token' => env('GEOREF_TOKEN'),
       'fallback_url' => env('GEOREF_FALLBACK_URL', 'https://apis.datos.gob.ar/georef/api'),
   ],
   ```

3. Add `GEOREF_URL` and `GEOREF_TOKEN` to `.env`.
4. Use it:

   ```php
   use App\Services\GeorefService;

   $georef = app(GeorefService::class);

   $georef->provincias(['nombre' => 'cordoba']);                       // array or null
   $georef->localidades(['provincia' => '02', 'max' => 50, 'campos' => 'basico']);
   $georef->calles(['localidad_censal' => '02098010', 'nombre' => 'santa fe']);
   $georef->direccion('av santa fe 3253', ['localidad_censal' => '02098010']); // first match or null
   $georef->ubicacion(-34.5889, -58.4106);
   $georef->geometria('departamentos', '06805');                     // own service only
   ```

Each method returns the decoded answer, or `null` when both sources fail. A bad parameter throws an
`InvalidArgumentException` with the `errores` list, because a retry cannot fix it.
