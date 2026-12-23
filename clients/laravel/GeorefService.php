<?php

namespace App\Services;

use Illuminate\Http\Client\ConnectionException;
use Illuminate\Http\Client\Response;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Log;
use InvalidArgumentException;

/**
 * Client for the self-hosted georef API, with the official georef API of Argentina as fallback.
 * Both answer the same paths with the same shape, so one parser serves both. See API.md.
 *
 * config/services.php:
 *   'georef' => [
 *       'url' => env('GEOREF_URL'),          // https://georef.example.com/api
 *       'token' => env('GEOREF_TOKEN'),
 *       'fallback_url' => env('GEOREF_FALLBACK_URL', 'https://apis.datos.gob.ar/georef/api'),
 *   ],
 *
 * Every method returns the decoded answer, or null when no source answers.
 */
class GeorefService
{
    private const TIMEOUT = 5;

    private const CACHE_TTL = 86400;

    // after a failure the own service is skipped for this long, so a request does not wait for a timeout
    private const DOWN_TTL = 60;

    public function provincias(array $params = []): ?array
    {
        return $this->get('provincias', $params);
    }

    public function departamentos(array $params = []): ?array
    {
        return $this->get('departamentos', $params);
    }

    public function municipios(array $params = []): ?array
    {
        return $this->get('municipios', $params);
    }

    public function localidadesCensales(array $params = []): ?array
    {
        return $this->get('localidades-censales', $params);
    }

    public function asentamientos(array $params = []): ?array
    {
        return $this->get('asentamientos', $params);
    }

    public function localidades(array $params = []): ?array
    {
        return $this->get('localidades', $params);
    }

    public function calles(array $params = []): ?array
    {
        return $this->get('calles', $params);
    }

    public function direcciones(string $direccion, array $params = []): ?array
    {
        return $this->get('direcciones', ['direccion' => $direccion, ...$params]);
    }

    /**
     * The first match of an address that has a place, or null when none has one or no source answers.
     * Both sources also list the streets of that name that have no place for the number: `ubicacion` is null there.
     */
    public function direccion(string $direccion, array $params = []): ?array
    {
        $matches = $this->direcciones($direccion, ['max' => 10, ...$params])['direcciones'] ?? [];

        foreach ($matches as $match) {
            // `aplanar` gives `ubicacion_lat` in place of `ubicacion.lat`
            if (($match['ubicacion']['lat'] ?? $match['ubicacion_lat'] ?? null) !== null) {
                return $match;
            }
        }

        return null;
    }

    public function ubicacion(float $lat, float $lon): ?array
    {
        return $this->get('ubicacion', ['lat' => $lat, 'lon' => $lon]);
    }

    /**
     * The outline of a place as a GeoJSON Feature. Only the own service has it, so there is no fallback.
     * $list is a list path: provincias, departamentos, municipios, localidades-censales, ..., calles.
     */
    public function geometria(string $list, string $id, bool $completa = false): ?array
    {
        $path = $list.'/'.rawurlencode($id).'/geometria';
        $params = $completa ? ['completa' => 'true'] : [];

        return $this->cached($path, $params, fn () => $this->fromOwn($path, $params));
    }

    /**
     * Any list or lookup path of the georef API, for what the methods above do not cover.
     * Booleans become 'true' or 'false', the form that both sources read.
     */
    public function get(string $path, array $params = []): ?array
    {
        $params = array_map(fn ($value) => is_bool($value) ? ($value ? 'true' : 'false') : $value, $params);

        return $this->cached($path, $params, fn () => $this->fromOwn($path, $params) ?? $this->fromFallback($path, $params));
    }

    // ------------------------------------------------------------------------------

    private function cached(string $path, array $params, callable $resolve): ?array
    {
        ksort($params);
        $key = 'georef:'.$path.':'.md5(http_build_query($params));

        $value = Cache::get($key);

        if (is_array($value)) {
            return $value;
        }

        $fresh = $resolve();

        // a failure is never cached, so the next call tries again
        if ($fresh !== null) {
            Cache::put($key, $fresh, self::CACHE_TTL);
        }

        return $fresh;
    }

    private function fromOwn(string $path, array $params): ?array
    {
        $url = config('services.georef.url');
        $token = config('services.georef.token');

        if (! $url || ! $token || Cache::has('georef:own-down')) {
            return null;
        }

        $response = $this->send(rtrim($url, '/').'/'.$path, $params, $token);

        // an unknown id: the service works
        if ($response?->status() === 404) {
            return null;
        }

        $answer = $this->decode($path, $response);

        if ($answer === null) {
            Cache::put('georef:own-down', true, self::DOWN_TTL);
        }

        return $answer;
    }

    private function fromFallback(string $path, array $params): ?array
    {
        $url = config('services.georef.fallback_url', 'https://apis.datos.gob.ar/georef/api');

        if (! $url) {
            return null;
        }

        return $this->decode($path, $this->send(rtrim($url, '/').'/'.$path, $params));
    }

    /** The response, or null when the source does not answer. */
    private function send(string $url, array $params, ?string $token = null): ?Response
    {
        // the firewall of the official api refuses requests without a user agent
        $request = Http::acceptJson()->withUserAgent('georef-client')->timeout(self::TIMEOUT);

        try {
            return ($token ? $request->withToken($token) : $request)->get($url, $params);
        } catch (ConnectionException $e) {
            Log::warning('georef: no answer', ['url' => $url, 'error' => $e->getMessage()]);

            return null;
        }
    }

    /**
     * The decoded answer, or null when the source failed. A 400 throws: the request is wrong, and the other
     * source would give the same error.
     */
    private function decode(string $path, ?Response $response): ?array
    {
        if ($response === null) {
            return null;
        }

        if ($response->status() === 400) {
            throw new InvalidArgumentException("georef: bad request to {$path}: ".json_encode($response->json('errores')));
        }

        if ($response->successful() && is_array($response->json())) {
            return $response->json();
        }

        // a 401 is a wrong token in the config, not an outage
        Log::log($response->status() === 401 ? 'error' : 'warning', 'georef: error', [
            'url' => (string) $response->effectiveUri(),
            'status' => $response->status(),
        ]);

        return null;
    }
}
