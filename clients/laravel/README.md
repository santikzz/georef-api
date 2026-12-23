# Laravel client

`GeorefService.php` calls the georef-api service first and the official georef API second. Both answer the same
paths in the same shape (see `../../API.md`). Needs Laravel 10 or later. No package to install.

## Install in a project

1. Copy `GeorefService.php` to `app/Services/GeorefService.php`.
2. Copy `GeorefServiceTest.php` to `tests/Feature/GeorefServiceTest.php`.
3. Add to `config/services.php`:

   ```php
   'georef' => [
       'url' => env('GEOREF_URL'),
       'token' => env('GEOREF_TOKEN'),
       'fallback_url' => env('GEOREF_FALLBACK_URL', 'https://apis.datos.gob.ar/georef/api'),
   ],
   ```

4. Add to `.env` (the token comes from `token:create <app-name>` on the service):

   ```ini
   GEOREF_URL=https://georef.example.com/api
   GEOREF_TOKEN=grf_...
   ```

5. Run `php artisan test --filter=GeorefServiceTest`.

## Use

```php
$georef = app(\App\Services\GeorefService::class);

$georef->provincias(['nombre' => 'cordoba']);
$georef->localidades(['provincia' => '02', 'max' => 100, 'campos' => 'basico']);
$georef->calles(['localidad_censal' => '02098010', 'nombre' => 'santa fe']);
$georef->direccion('av santa fe 3253', ['provincia' => '02']);   // first match with a place, or null
$georef->ubicacion(-34.5889, -58.4106);
$georef->geometria('departamentos', '06805');                   // own service only
$georef->get('asentamientos', ['provincia' => '06']);           // any other path
```

## Rules for the code that uses it

Read "Gotchas of the data" in `../../API.md` before you write a street picker or a geocoder. The short form:

- `direcciones()` gives one item for each street that matches. An item can have `ubicacion` null. `direccion()`
  gives the first item that has a place.
- For the address of a picked street, take the item with its `calle.id`, then one with the same name, and only
  items that have a place. Do not take the first item of the list.
- Fall back to `geometria('calles', $id)` for a point on the street, then to the centroid of the town.
- The town of a street is its `localidad_censal`, never the first digits of its id.
- After a deploy of the service that changes answers, run `php artisan cache:clear` in the app, or wait a day.

## Behavior

- Each method returns the decoded answer, or `null` when no source answers.
- An answer is cached for a day in the default cache store. A failure is never cached.
- After a timeout, a 5xx, a 401 or a 429, the own service is skipped for 60 seconds.
- A 400 throws `InvalidArgumentException`: the request is wrong, and the other source would refuse it too.
- `geometria` has no fallback: the official API has no such endpoint.
- Timeout: 5 seconds for each source.
- Call it from server-side code only. The token must not reach a browser.
- Show "Fuente: Servicio Georef - argentina.gob.ar/georef" where the data appears (CC BY 4.0).
