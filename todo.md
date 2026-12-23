# Todo

What is broken, missing or pending in this service. Remove an item when it is done. `API.md` lists what differs
from the official API on purpose; this file lists what is still wrong or not built.

## Pending (do first)

- [ ] **Deploy the search and address fixes of 2026-12-23.** The migration `2026_12_23_000002_add_name_search`
      runs at start: about 40 s to 2 min, and about 600 MB of free disk for the rewrite of `streets`. No import is
      needed. After the deploy, run the checks of "Check after a deploy or an import" in `README.md`.
- [ ] **Update the client apps.** Copy `clients/laravel/GeorefService.php` again (the `direccion()` helper now
      skips matches without a place), and make each `geocode()` ignore a `/direcciones` item whose `ubicacion` is
      null. Then clear the cache of each app: an answer stays a day. Done in anda-web. Not done in matcheemos and
      genial-nfc.
- [ ] **genial-nfc: import again the cities that it imported before 2026-12-23.** Its local tables hold the streets
      of the old wrong labels (Olavarría had 75 streets of Hinojo). `php artisan georef:import <city>`.

## Broken in the data of georef (worked around, not fixed at the source)

- [ ] **Streets filed under a neighbor town** (12,534 of 333,800). The import moves them by geometry. The official
      API still has them wrong, so the fallback of the client gives other streets for those towns (Olavarría,
      Necochea, Luján, Zárate, Campana and more). Upstream issue: `datosgobar/georef-ar-api#245`, open. To do:
      report the full list upstream.
- [ ] **Blocks with a range that is too wide** (18,497 blocks on 6,789 streets, such as 0 to 3999). The address
      search prefers the side of the right parity and the shortest range. A number that only a wide block holds
      still lands on that block. To do: ignore a range that is wider than the block is long (more than about 2
      numbers for each meter).
- [ ] **Two or more blocks with the same range on one street** (OCOMPIS 2140 to 2198, three blocks 25 to 76 m apart).
      The first by id wins. No signal in the data says which one is right.
- [ ] **One street in pieces**: 9% of the named rows share their name with another row of the same town, each with
      its own id, and half of those pieces are far apart. Variants of one street also exist (`56 GRL PAZ`,
      `GRAL PAZ`, `PROL GRAL PAZ` in Olavarría). The API returns them as georef has them. To do, if a client needs
      it: a `grupo` field that joins the pieces that touch.
- [ ] **Unnamed streets**: 133,713 rows are `CALLE SN` or the like. Lists return them. Clients filter them out.
      To do, if useful: a parameter to leave them out.
- [ ] **75% of the streets have no number ranges.** `/direcciones` gives `ubicacion: null` there. No fix without
      another data source.

## Missing, compared with the live official API (v2.0)

- [ ] `/ubicacion`: `calle` with a door number (`altura`) and `nomenclatura`. This service gives `calle_cercana`
      with a distance.
- [ ] The lists of v2: `aglomerados`, `fracciones-censales`, `radios-censales`, `establecimientos-educativos` and
      the university list. Their bulk files are not imported.
- [ ] The option of `/direcciones` that moves the point to the side of the street, and the `interseccion` parameter.
- [ ] `formato=csv|xml|geojson|shp`, and the POST bulk variant.
- [ ] Names with a wrong letter in every answer. Here they come only when nothing else matches (the official API
      mixes them in: ROMA also gives SANTA ROSA).
- [ ] An address between two streets ("A 100 entre B y C") is read as an address on A.

## Not built

- [ ] **A parity command.** The comparison of 2026-12-23 was made with scratch scripts that are gone. Build
      `georef:compare`: draw a sample of streets and blocks from the database, ask this service and the official
      API (40 requests per minute, 10,000 per day), and print how many names and points agree. Run it after each
      georef version.
- [ ] A notice when an import fails (now: the exit code, the log and `GET /api/estado`).
- [ ] Usage metrics per token (deferred by the owner).
- [ ] Hand-made places: barrios outside Buenos Aires city, and barrio outlines. Georef has no such data.

## Slow paths

- [ ] A name search with a wrong letter and no other match reads all of `search_terms` for each word: about 0.25 s.
      A trigram index on `search_terms.word` cuts it.
- [ ] A name search for a word that most streets have ("calle") sorts about 139,000 rows: about 0.4 s.
- [ ] The import of `calles` takes about twice the time since the `words` column (207 s on the dev machine).
