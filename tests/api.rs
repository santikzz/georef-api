use app::models::ApiToken;
use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

/// a small Argentina: three provinces, the department, municipality and census locality of Río Cuarto, two
/// streets that cross there, two blocks of 100 numbers on a straight line, and one block far from them with a
/// range that is too wide, as georef has.
const FIXTURE: &str = r#"INSERT INTO imports (dataset, version, loaded_rows, status, finished_at)
           VALUES ('provincias', '13.0.0', 3, 'done', now()), ('calles', '12.0.0', 9, 'failed', now());

           INSERT INTO places (kind, id, name, name_norm, province_id, department_id, local_government_id,
                               census_locality_id, geom, outline, doc, import_id, retired_at)
           SELECT kind, doc->>'id', doc->>'nombre', lower(unaccent(doc->>'nombre')),
                  CASE WHEN kind = 'provincias' THEN doc->>'id' ELSE doc->'provincia'->>'id' END,
                  doc->'departamento'->>'id', doc->'gobierno_local'->>'id', doc->'localidad_censal'->>'id',
                  ST_GeomFromText(wkt, 4326),
                  CASE WHEN wkt LIKE 'POLYGON%' THEN ST_Envelope(ST_GeomFromText(wkt, 4326)) END,
                  doc, 1, retired_at
           FROM (VALUES
               ('provincias', '{"id":"14","nombre":"Córdoba","nombre_completo":"Provincia de Córdoba","fuente":"IGN","categoria":"Provincia","centroide":{"lat":-32.5,"lon":-64},"iso_id":"AR-X","iso_nombre":"Córdoba"}'::jsonb,
                'POLYGON((-66 -35, -62 -35, -62 -30, -66 -30, -66 -35))', NULL::timestamptz),
               ('provincias', '{"id":"06","nombre":"Buenos Aires","centroide":{"lat":-36.6,"lon":-60.5}}',
                'POLYGON((-63 -41, -56 -41, -56 -36, -63 -36, -63 -41))', NULL),
               ('provincias', '{"id":"02","nombre":"Ciudad Autónoma de Buenos Aires","centroide":{"lat":-34.6,"lon":-58.4}}',
                'POLYGON((-58.6 -34.7, -58.3 -34.7, -58.3 -34.5, -58.6 -34.5, -58.6 -34.7))', NULL),
               ('departamentos', '{"id":"14098","nombre":"Río Cuarto","nombre_completo":"Departamento Río Cuarto","provincia":{"id":"14","nombre":"Córdoba","interseccion":0.11},"fuente":"IGN","categoria":"Departamento","centroide":{"lat":-33.2,"lon":-64.3}}',
                'POLYGON((-65 -34, -63.5 -34, -63.5 -32.5, -65 -32.5, -65 -34))', NULL),
               ('departamentos', '{"id":"14999","nombre":"Río Viejo","provincia":{"id":"14","nombre":"Córdoba"},"centroide":{"lat":-31,"lon":-63}}',
                'POLYGON((-63.4 -31.2, -63 -31.2, -63 -30.8, -63.4 -30.8, -63.4 -31.2))', now()),
               ('departamentos', '{"id":"06280","nombre":"General Alvarado","provincia":{"id":"06","nombre":"Buenos Aires"},"centroide":{"lat":-38.2,"lon":-57.9}}',
                'POLYGON((-58.2 -38.5, -57.6 -38.5, -57.6 -38, -58.2 -38, -58.2 -38.5))', NULL),
               ('departamentos', '{"id":"02007","nombre":"Comuna 1","provincia":{"id":"02","nombre":"Ciudad Autónoma de Buenos Aires"},"centroide":{"lat":-34.6,"lon":-58.37}}',
                'POLYGON((-58.4 -34.63, -58.35 -34.63, -58.35 -34.58, -58.4 -34.58, -58.4 -34.63))', NULL),
               ('gobiernos_locales', '{"id":"140490","nombre":"Río Cuarto","provincia":{"id":"14","nombre":"Córdoba"},"fuente":"DPE","centroide":{"lat":-33.12,"lon":-64.35}}',
                'POLYGON((-64.4 -33.2, -64.3 -33.2, -64.3 -33.05, -64.4 -33.05, -64.4 -33.2))', NULL),
               ('localidades_censales', '{"id":"14098230","nombre":"Río Cuarto","fuente":"INDEC","provincia":{"id":"14","nombre":"Córdoba"},"departamento":{"id":"14098","nombre":"Río Cuarto"},"gobierno_local":{"id":"140490","nombre":"Río Cuarto"},"categoria":"Localidad simple","funcion":null,"centroide":{"lat":-33.12,"lon":-64.35}}',
                'POLYGON((-64.4 -33.2, -64.3 -33.2, -64.3 -33.05, -64.4 -33.05, -64.4 -33.2))', NULL),
               ('asentamientos', '{"id":"14098A77","nombre":"Tres Pozos","provincia":{"id":"14","nombre":"Córdoba"},"departamento":{"id":"14098","nombre":"Río Cuarto"},"gobierno_local":{"id":null,"nombre":null},"localidad_censal":{"id":null,"nombre":null},"categoria":"Paraje","centroide":{"lat":-32.4,"lon":-64.1}}',
                'POINT(-64.1 -32.4)', NULL)
           ) AS fixture(kind, doc, wkt, retired_at);

           INSERT INTO streets (id, name, name_norm, category, province_id, department_id, census_locality_id,
                                locality_id, geom, doc, import_id)
           SELECT doc->>'id', doc->>'nombre', lower(unaccent(doc->>'nombre')), doc->>'categoria',
                  doc->'provincia'->>'id', doc->'departamento'->>'id', doc->'localidad_censal'->>'id',
                  doc->'localidad'->>'id', ST_GeomFromText(wkt, 4326), doc, 1
           FROM (VALUES
               ('{"id":"140982300000100","nombre":"AV SAN MARTIN","fuente":"INDEC","categoria":"AV","provincia":{"id":"14","nombre":"Córdoba"},"departamento":{"id":"14098","nombre":"Río Cuarto"},"localidad_censal":{"id":"14098230","nombre":"Río Cuarto"},"localidad":{"id":"14098230","nombre":"Río Cuarto"},"altura":{"inicio":{"derecha":1000,"izquierda":1001},"fin":{"derecha":1198,"izquierda":1199}}}'::jsonb,
                'MULTILINESTRING((-64.35 -33.12, -64.33 -33.12))'),
               ('{"id":"140982300000200","nombre":"BELGRANO","fuente":"INDEC","categoria":"CALLE","provincia":{"id":"14","nombre":"Córdoba"},"departamento":{"id":"14098","nombre":"Río Cuarto"},"localidad_censal":{"id":"14098230","nombre":"Río Cuarto"},"localidad":{"id":null,"nombre":null},"altura":{"inicio":{"derecha":0,"izquierda":0},"fin":{"derecha":0,"izquierda":0}}}',
                'MULTILINESTRING((-64.34 -33.13, -64.34 -33.11))'),
               ('{"id":"062800400000300","nombre":"SAN MARTIN","fuente":"INDEC","categoria":"CALLE","provincia":{"id":"06","nombre":"Buenos Aires"},"departamento":{"id":"06280","nombre":"General Alvarado"},"localidad_censal":{"id":"06280040","nombre":"Miramar"},"localidad":{"id":null,"nombre":null},"altura":{"inicio":{"derecha":0,"izquierda":0},"fin":{"derecha":0,"izquierda":0}}}',
                'MULTILINESTRING((-57.84 -38.27, -57.83 -38.27))')
           ) AS fixture(doc, wkt);

           INSERT INTO blocks (id, street_id, start_left, start_right, end_left, end_right, geom, import_id) VALUES
               ('1409823000001000000001', '140982300000100', 1001, 1000, 1099, 1098,
                ST_GeomFromText('MULTILINESTRING((-64.35 -33.12, -64.34 -33.12))', 4326), 1),
               ('1409823000001000000002', '140982300000100', 1101, 1100, 1199, 1198,
                ST_GeomFromText('MULTILINESTRING((-64.34 -33.12, -64.33 -33.12))', 4326), 1),
               ('1409823000001000000003', '140982300000100', 1, 0, 3999, 0,
                ST_GeomFromText('MULTILINESTRING((-64.32 -33.12, -64.31 -33.12))', 4326), 1),
               ('0628004000003000000001', '062800400000300', 0, 0, 0, 0,
                ST_GeomFromText('MULTILINESTRING((-57.84 -38.27, -57.83 -38.27))', 4326), 1);

           INSERT INTO intersections (id, street_a_id, street_b_id, geom, import_id) VALUES
               ('140982300000200-140982300000100-01', '140982300000200', '140982300000100',
                ST_GeomFromText('POINT(-64.34 -33.12)', 4326), 1);

           INSERT INTO search_terms (word)
           SELECT DISTINCT word FROM streets, regexp_split_to_table(name_norm, ' ') AS word;"#;

/// loads the fixture and returns a token for the requests of the test.
async fn seed() -> laravel::Result<String> {
    db::default_connection()?.query(FIXTURE).unprepared().await?;

    let (_, token) = ApiToken::create("tests", None, None).await?;

    Ok(token)
}

#[laravel::test]
async fn the_api_needs_a_token_that_is_not_revoked(app: Application) -> laravel::Result<()> {
    let (token, plaintext) = ApiToken::create("a client", None, None).await?;

    app.get("/up").await.assert_ok();
    app.get("/api/provincias")
        .await
        .assert_unauthorized()
        .assert_json(json!({ "message": "Unauthenticated." }));
    app.get("/api/provincias")
        .token("grf_unknown")
        .await
        .assert_unauthorized();
    app.get("/api/provincias").token(&plaintext).await.assert_ok();

    assert!(ApiToken::revoke(token.id).await?);

    app.get("/api/provincias").token(&plaintext).await.assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn the_use_of_a_token_is_written_once_per_hour(app: Application) -> laravel::Result<()> {
    let (_, plaintext) = ApiToken::create("a client", None, None).await?;
    let last_used_at = async || ApiToken::all().await.map(|tokens| tokens[0].last_used_at);

    app.freeze_time();
    app.get("/api/estado").token(&plaintext).await.assert_ok();
    let first = last_used_at().await?;
    assert!(first.is_some());

    app.travel(59.minutes());
    app.get("/api/estado").token(&plaintext).await.assert_ok();
    assert_eq!(last_used_at().await?, first);

    app.travel(2.minutes());
    app.get("/api/estado").token(&plaintext).await.assert_ok();
    assert!(last_used_at().await? > first);

    Ok(())
}

fn two_requests_per_minute() -> Application {
    app::testing::configure()
        .with_env("GEOREF_RATE_LIMIT_PER_MINUTE", "2")
        .create()
}

#[laravel::test(app = two_requests_per_minute)]
async fn each_token_has_its_own_rate_limit(app: Application) -> laravel::Result<()> {
    let (_, first) = ApiToken::create("first", None, None).await?;
    let (_, second) = ApiToken::create("second", None, None).await?;

    app.get("/api/estado").token(&first).await.assert_ok();
    app.get("/api/estado")
        .token(&first)
        .await
        .assert_ok()
        .assert_header("x-ratelimit-remaining", "0");
    app.get("/api/estado")
        .token(&first)
        .await
        .assert_too_many_requests()
        .assert_header_present("retry-after");

    // the same ip with another token is another client
    app.get("/api/estado").token(&second).await.assert_ok();

    Ok(())
}

#[laravel::test(app = two_requests_per_minute)]
async fn a_token_can_have_its_own_limit_or_none(app: Application) -> laravel::Result<()> {
    let (_, unlimited) = ApiToken::create("unlimited", None, Some(0)).await?;
    let (_, three) = ApiToken::create("three", None, Some(3)).await?;

    for _ in 0..5 {
        app.get("/api/estado").token(&unlimited).await.assert_ok();
    }

    for _ in 0..3 {
        app.get("/api/estado").token(&three).await.assert_ok();
    }
    app.get("/api/estado").token(&three).await.assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn an_expired_token_is_refused(app: Application) -> laravel::Result<()> {
    let (_, plaintext) = ApiToken::create("for a month", Some(30), None).await?;

    app.get("/api/estado").token(&plaintext).await.assert_ok();

    app.travel((31 * 24).hours());

    app.get("/api/estado").token(&plaintext).await.assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn tokens_are_managed_from_the_console(app: Application) -> laravel::Result<()> {
    app.command("token:create forever --limit=0").await.assert_successful();
    app.command("token:create trial --days=7 --limit=60")
        .await
        .assert_successful();
    app.command("token:create bad --days=0").await.assert_failed();

    let tokens = ApiToken::all().await?;
    assert_eq!(tokens.len(), 2);
    assert_eq!((tokens[0].expires_at, tokens[0].rate_limit_per_minute), (None, Some(0)));
    assert!(tokens[1].expires_at.is_some());
    assert_eq!(tokens[1].rate_limit_per_minute, Some(60));

    let output = app.command("token:list").await;
    output.assert_output_contains("never").assert_output_contains("none");

    for token in tokens {
        app.command(&format!("token:revoke {}", token.id))
            .await
            .assert_successful();
    }

    Ok(())
}

#[laravel::test]
async fn a_token_is_created_from_the_console(app: Application) -> laravel::Result<()> {
    app.command("token:create kit")
        .await
        .assert_successful()
        .assert_output_contains("grf_");

    let token = &ApiToken::all().await?[0];
    assert_eq!(token.name, "kit");

    app.command("token:list").await.assert_output_contains("kit");
    app.command(&format!("token:revoke {}", token.id))
        .await
        .assert_successful();
    app.command(&format!("token:revoke {}", token.id)).await.assert_failed();

    Ok(())
}

#[laravel::test]
async fn a_name_search_ignores_accents_and_small_typos(app: Application) -> laravel::Result<()> {
    let token = seed().await?;

    // "CÓRDOBA" with its accent, a typo, and the start of the name
    for name in ["cordoba", "C%C3%93RDOBA", "cordba", "cord"] {
        app.get(format!("/api/provincias?nombre={name}"))
            .token(&token)
            .await
            .assert_ok()
            .assert_json(json!({
                "provincias": [{ "id": "14", "nombre": "Córdoba", "centroide": { "lat": -32.5, "lon": -64 } }],
                "cantidad": 1,
                "total": 1,
                "inicio": 0,
            }));
    }

    // a synonym is its word, the words come in any order, and a stop word does not count
    for (list, name, id) in [
        ("calles", "avenida%20san%20martin", "140982300000100"),
        ("calles", "martin%20san%20av", "140982300000100"),
        ("calles", "avda%20de%20san%20mart", "140982300000100"),
        ("provincias", "caba", "02"),
        ("provincias", "capital%20federal", "02"),
        ("provincias", "bs%20as", "06"),
        ("provincias", "cba", "14"),
    ] {
        app.get(format!("/api/{list}?nombre={name}&campos=id"))
            .token(&token)
            .await
            .assert_json_path(&format!("{list}.0.id"), id);
    }

    // one wrong letter in a word of four letters or more, when no name has the text
    app.get("/api/calles?nombre=av%20san%20matin")
        .token(&token)
        .await
        .assert_json_path("calles.0.id", "140982300000100");
    app.get("/api/provincias?nombre=cordba&exacto")
        .token(&token)
        .await
        .assert_json_path("total", 0);

    // the same name comes first, the names that contain it come next
    app.get("/api/provincias?nombre=buenos%20aires&campos=basico")
        .token(&token)
        .await
        .assert_json_path(
            "provincias",
            json!([
                { "id": "06", "nombre": "Buenos Aires" },
                { "id": "02", "nombre": "Ciudad Autónoma de Buenos Aires" },
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn campos_selects_fields_and_aplanar_makes_them_flat(app: Application) -> laravel::Result<()> {
    let token = seed().await?;

    app.get("/api/departamentos?id=14098&campos=provincia,fuente&aplanar")
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path(
            "departamentos.0",
            json!({
                "fuente": "IGN",
                "id": "14098",
                "nombre": "Río Cuarto",
                "provincia_id": "14",
                "provincia_interseccion": 0.11,
                "provincia_nombre": "Córdoba",
            }),
        )
        .assert_json_path("parametros.id", json!(["14098"]))
        .assert_json_path("parametros.aplanar", true);

    // the bulk files call `gobierno_local` what the official api calls `municipio`
    app.get("/api/localidades-censales?campos=municipio.nombre")
        .token(&token)
        .await
        .assert_json_path(
            "localidades_censales",
            json!([{ "id": "14098230", "nombre": "Río Cuarto", "municipio": { "nombre": "Río Cuarto" } }]),
        );

    Ok(())
}

#[laravel::test]
async fn a_parent_filter_takes_an_id_or_a_name(app: Application) -> laravel::Result<()> {
    let token = seed().await?;
    let ids = |response: &TestResponse| -> Vec<String> {
        response.json()["departamentos"]
            .as_array()
            .expect("the response has a list")
            .iter()
            .map(|item| item["id"].as_str().unwrap_or_default().to_owned())
            .collect()
    };

    // the retired department of the province is not in a list
    let by_id = app.get("/api/departamentos?provincia=14").token(&token).await;
    assert_eq!(ids(&by_id), ["14098"]);

    // "buenos aires" is the province, not also the city of that name
    let by_name = app
        .get("/api/departamentos?provincia=buenos%20aires")
        .token(&token)
        .await;
    assert_eq!(ids(&by_name), ["06280"]);

    // a client that holds the id of a retired row still finds it
    let retired = app.get("/api/departamentos?id=14999").token(&token).await;
    assert_eq!(ids(&retired), ["14999"]);

    app.get("/api/municipios?provincia=cordoba")
        .token(&token)
        .await
        .assert_json_path("municipios.0.id", "140490");
    app.get("/api/gobiernos-locales?provincia=06")
        .token(&token)
        .await
        .assert_json_path("total", 0);

    Ok(())
}

#[laravel::test]
async fn streets_are_listed_inside_a_census_locality(app: Application) -> laravel::Result<()> {
    let token = seed().await?;

    app.get("/api/calles?nombre=san%20martin")
        .token(&token)
        .await
        .assert_json_path("total", 2);

    app.get("/api/calles?nombre=san%20martin&localidad_censal=14098230")
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("total", 1)
        .assert_json(json!({
            "calles": [{
                "id": "140982300000100",
                "nombre": "AV SAN MARTIN",
                "categoria": "AV",
                "nomenclatura": "AV SAN MARTIN, Río Cuarto, Río Cuarto, Córdoba",
                "altura": { "inicio": { "derecha": 1000 }, "fin": { "izquierda": 1199 } },
                "localidad_censal": { "id": "14098230" },
            }],
        }));

    app.get("/api/calles?localidad_censal=rio%20cuarto&categoria=calle")
        .token(&token)
        .await
        .assert_json_path("calles.0.nombre", "BELGRANO")
        .assert_json_path("total", 1);

    Ok(())
}

#[laravel::test]
async fn an_address_gets_its_place_on_the_block(app: Application) -> laravel::Result<()> {
    let token = seed().await?;

    // 1049 is an odd number: it goes on the odd side of the first block (1001 to 1099), 48 of its 98 numbers in.
    // the block with the range 1 to 3999 holds it too, and the shorter range wins
    app.get("/api/direcciones?direccion=Av.%20San%20Mart%C3%ADn%201049%202%C2%B0%20B&provincia=cordoba")
        .token(&token)
        .await
        .assert_ok()
        .assert_json(json!({
            "direcciones": [{
                "altura": { "valor": 1049, "unidad": null },
                "calle": { "id": "140982300000100", "nombre": "AV SAN MARTIN", "categoria": "AV" },
                "calle_cruce_1": { "id": null, "nombre": null, "categoria": null },
                "piso": "2° B",
                "nomenclatura": "AV SAN MARTIN 1049, Río Cuarto, Río Cuarto, Córdoba",
                "provincia": { "id": "14", "nombre": "Córdoba" },
                "departamento": { "id": "14098" },
                "localidad_censal": { "id": "14098230" },
                "localidad": { "id": "14098230", "nombre": "Río Cuarto" },
            }],
            "cantidad": 1,
            "total": 1,
            "parametros": { "direccion": { "calles": ["Av San Martín"], "tipo": "simple" } },
        }))
        .assert_json_path_where("direcciones.0.ubicacion.lat", |lat: f64| (lat + 33.12).abs() < 1e-9)
        .assert_json_path_where("direcciones.0.ubicacion.lon", |lon: f64| {
            (lon + 64.35 - 0.01 * 48.0 / 98.0).abs() < 1e-9
        });

    // only the block with the wide range holds 2001
    app.get("/api/direcciones?direccion=av%20san%20martin%202001&campos=ubicacion&aplanar")
        .token(&token)
        .await
        .assert_json_path("total", 1)
        .assert_json_path_where("direcciones.0.ubicacion_lon", |lon: f64| {
            (lon + 64.32 - 0.01 * 2000.0 / 3998.0).abs() < 1e-9
        });

    // no block holds the number: each street comes without a place, as in the official api
    app.get("/api/direcciones?direccion=San%20Martin%205000")
        .token(&token)
        .await
        .assert_json(json!({
            "direcciones": [
                { "calle": { "id": "062800400000300" }, "ubicacion": { "lat": null, "lon": null } },
                { "calle": { "id": "140982300000100" }, "ubicacion": { "lat": null, "lon": null } },
            ],
            "total": 2,
        }));

    // `exacto` leaves out a street without a block for the number
    app.get("/api/direcciones?direccion=San%20Martin%205000&exacto")
        .token(&token)
        .await
        .assert_json_path("total", 0);

    // a block without numbers takes the address without a number, at its center
    app.get("/api/direcciones?direccion=San%20Martin&provincia=06&campos=ubicacion&aplanar")
        .token(&token)
        .await
        .assert_json_path("total", 1)
        .assert_json_path_where("direcciones.0.ubicacion_lon", |lon: f64| (lon + 57.835).abs() < 1e-9);

    Ok(())
}

#[laravel::test]
async fn a_corner_is_the_point_where_two_streets_cross(app: Application) -> laravel::Result<()> {
    let token = seed().await?;

    app.get("/api/direcciones?direccion=San%20Martin%20y%20Belgrano")
        .token(&token)
        .await
        .assert_ok()
        .assert_json(json!({
            "direcciones": [{
                "calle": { "nombre": "AV SAN MARTIN" },
                "calle_cruce_1": { "nombre": "BELGRANO" },
                "nomenclatura": "AV SAN MARTIN (ESQUINA BELGRANO), Río Cuarto, Río Cuarto, Córdoba",
                "ubicacion": { "lat": -33.12, "lon": -64.34 },
            }],
            "total": 1,
        }));

    app.get("/api/direcciones?direccion=Belgrano%20esquina%20Mitre")
        .token(&token)
        .await
        .assert_json_path("total", 0);

    Ok(())
}

#[laravel::test]
async fn a_point_gets_the_places_that_contain_it(app: Application) -> laravel::Result<()> {
    let token = seed().await?;

    // 0.0001 degrees of latitude from the first block of the avenue: 11 meters
    app.get("/api/ubicacion?lat=-33.1201&lon=-64.345&campos=completo")
        .token(&token)
        .await
        .assert_ok()
        .assert_json(json!({
            "ubicacion": {
                "lat": -33.1201,
                "lon": -64.345,
                "provincia": { "id": "14", "nombre": "Córdoba", "fuente": "IGN" },
                "departamento": { "id": "14098", "nombre": "Río Cuarto", "fuente": "IGN" },
                "municipio": { "id": "140490", "nombre": "Río Cuarto", "fuente": "DPE" },
                "gobierno_local": { "id": "140490", "nombre": "Río Cuarto", "fuente": "DPE" },
                "localidad_censal": { "id": "14098230", "nombre": "Río Cuarto" },
                "calle_cercana": { "id": "140982300000100", "nombre": "AV SAN MARTIN" },
            },
            "parametros": { "lat": -33.1201, "lon": -64.345 },
        }))
        .assert_json_path_where("ubicacion.calle_cercana.distancia", |meters: f64| {
            (meters - 11.1).abs() < 0.2
        });

    // in the department, out of the town: no municipality, no census locality, no street at 200 meters
    app.get("/api/ubicacion?lat=-33.9&lon=-64.9")
        .token(&token)
        .await
        .assert_json_path(
            "ubicacion",
            json!({
                "lat": -33.9,
                "lon": -64.9,
                "provincia": { "id": "14", "nombre": "Córdoba" },
                "departamento": { "id": "14098", "nombre": "Río Cuarto" },
                "municipio": { "id": null, "nombre": null },
                "gobierno_local": { "id": null, "nombre": null },
                "localidad_censal": null,
                "calle_cercana": null,
            }),
        );

    app.get("/api/ubicacion?lat=10&lon=10")
        .token(&token)
        .await
        .assert_json_path("ubicacion.provincia", json!({ "id": null, "nombre": null }));

    Ok(())
}

#[laravel::test]
async fn a_bad_parameter_is_an_error_in_the_official_shape(app: Application) -> laravel::Result<()> {
    let token = seed().await?;

    app.get("/api/provincias?nombres=cordoba")
        .token(&token)
        .await
        .assert_bad_request()
        .assert_json(json!({
            "errores": [{
                "nombre_parametro": "nombres",
                "codigo_interno": 1000,
                "ubicacion": "querystring",
            }],
        }))
        .assert_json_path_where("errores.0.ayuda", |known: Vec<String>| {
            known.contains(&"nombre".to_owned())
        });

    let invalid = [
        ("/api/provincias?id=abc", "id", 1001),
        ("/api/provincias?max=0", "max", 1001),
        ("/api/provincias?max=5000&inicio=9000", "max", 1009),
        ("/api/provincias?orden=fecha", "orden", 1002),
        ("/api/provincias?campos=id,poblacion", "campos", 1002),
        ("/api/provincias?formato=csv", "formato", 1002),
        ("/api/provincias?nombre=a&nombre=b", "nombre", 1006),
        ("/api/provincias?departamento=14098", "departamento", 1000),
        ("/api/direcciones", "direccion", 1003),
        ("/api/ubicacion?lat=x&lon=-64", "lat", 1001),
        ("/api/ubicacion?lat=-91&lon=-64", "lat", 1001),
        ("/api/estado?x=1", "x", 1000),
    ];

    for (url, parameter, code) in invalid {
        app.get(url)
            .token(&token)
            .await
            .assert_bad_request()
            .assert_json_path("errores.0.nombre_parametro", parameter)
            .assert_json_path("errores.0.codigo_interno", code);
    }

    // a text of more than 200 characters is not a name
    app.get(format!("/api/provincias?nombre={}", "a".repeat(201)))
        .token(&token)
        .await
        .assert_bad_request();

    app.get("/api/barrios").token(&token).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_geometry_is_a_geojson_feature(app: Application) -> laravel::Result<()> {
    let token = seed().await?;

    // the outline of the fixture is the envelope of the polygon: the same square
    app.get("/api/departamentos/14098/geometria")
        .token(&token)
        .await
        .assert_ok()
        .assert_json(json!({
            "type": "Feature",
            "geometry": { "type": "Polygon" },
            "properties": { "id": "14098", "nombre": "Río Cuarto" },
        }));

    app.get("/api/asentamientos/14098A77/geometria")
        .token(&token)
        .await
        .assert_json_path("geometry", json!({ "type": "Point", "coordinates": [-64.1, -32.4] }));

    app.get("/api/calles/140982300000200/geometria?completa=true")
        .token(&token)
        .await
        .assert_json_path("geometry.type", "MultiLineString")
        .assert_json_path("properties.nomenclatura", "BELGRANO, Río Cuarto, Río Cuarto, Córdoba");

    app.get("/api/provincias/99/geometria")
        .token(&token)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_state_lists_the_last_import_of_each_dataset(app: Application) -> laravel::Result<()> {
    let token = seed().await?;

    app.get("/api/estado")
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("importacion_en_curso", false)
        .assert_json_count_at("datasets", 1)
        .assert_json(json!({ "datasets": [{ "dataset": "provincias", "version": "13.0.0", "registros": 3 }] }));

    db::query!("INSERT INTO imports (dataset, status) VALUES ('cuadras', 'running')")
        .insert()
        .await?;

    app.get("/api/estado")
        .token(&token)
        .await
        .assert_json_path("importacion_en_curso", true);

    Ok(())
}
