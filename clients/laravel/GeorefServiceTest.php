<?php

namespace Tests\Feature;

use App\Services\GeorefService;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use InvalidArgumentException;
use Tests\TestCase;

class GeorefServiceTest extends TestCase
{
    private const OWN = 'https://georef.test/api';

    private const OFFICIAL = 'https://official.test/api';

    protected function setUp(): void
    {
        parent::setUp();

        config([
            'cache.default' => 'array',
            'services.georef' => ['url' => self::OWN, 'token' => 'grf_test', 'fallback_url' => self::OFFICIAL],
        ]);
    }

    public function test_the_own_service_answers_first_with_the_token(): void
    {
        Http::fake([self::OWN.'/*' => Http::response(['provincias' => [['id' => '14']]])]);

        $this->assertSame('14', app(GeorefService::class)->provincias(['nombre' => 'cordoba'])['provincias'][0]['id']);

        Http::assertSent(fn (Request $request) => $request->hasHeader('Authorization', 'Bearer grf_test')
            && $request['nombre'] === 'cordoba');
        Http::assertSentCount(1);
    }

    public function test_a_down_service_falls_back_and_is_skipped_for_a_minute(): void
    {
        Http::fake([
            self::OWN.'/*' => Http::response(null, 502),
            self::OFFICIAL.'/*' => Http::response(['provincias' => [['id' => '02']]]),
        ]);

        $georef = app(GeorefService::class);

        $this->assertSame('02', $georef->provincias()['provincias'][0]['id']);
        $georef->departamentos();

        // own, official, then official only
        Http::assertSentCount(3);
        Http::assertNotSent(fn (Request $request) => str_starts_with($request->url(), self::OFFICIAL)
            && $request->hasHeader('Authorization'));
    }

    public function test_a_bad_parameter_throws_and_does_not_fall_back(): void
    {
        Http::fake([self::OWN.'/*' => Http::response(['errores' => [['nombre_parametro' => 'foo']]], 400)]);

        $this->expectException(InvalidArgumentException::class);

        try {
            app(GeorefService::class)->provincias(['foo' => 1]);
        } finally {
            Http::assertSentCount(1);
        }
    }

    public function test_a_failure_of_both_is_null_and_not_cached(): void
    {
        Http::fake(['*' => Http::sequence()
            ->push(null, 503)
            ->push(null, 503)
            ->push(['localidades' => []])]);

        $this->assertNull(app(GeorefService::class)->localidades());

        Cache::forget('georef:own-down');

        $this->assertSame(['localidades' => []], app(GeorefService::class)->localidades());
    }

    public function test_an_answer_is_cached(): void
    {
        Http::fake([self::OWN.'/*' => Http::response(['calles' => []])]);

        $georef = app(GeorefService::class);
        $georef->calles(['nombre' => 'santa fe', 'max' => 5]);
        $georef->calles(['max' => 5, 'nombre' => 'santa fe']);

        Http::assertSentCount(1);
    }

    public function test_an_unknown_geometry_is_null_and_the_service_stays_up(): void
    {
        Http::fake([self::OWN.'/*' => Http::response(['message' => 'Not Found'], 404)]);

        $this->assertNull(app(GeorefService::class)->geometria('provincias', '99'));
        $this->assertFalse(Cache::has('georef:own-down'));
    }

    public function test_an_address_gives_its_first_match(): void
    {
        // the first street has no block for the number
        Http::fake([self::OWN.'/*' => Http::response(['direcciones' => [
            ['calle' => ['nombre' => 'SANTA FE'], 'ubicacion' => ['lat' => null, 'lon' => null]],
            ['calle' => ['nombre' => 'AV SANTA FE'], 'ubicacion' => ['lat' => -34.58, 'lon' => -58.41]],
        ]])]);

        $match = app(GeorefService::class)->direccion('av santa fe 3253', ['provincia' => '02']);

        $this->assertSame('AV SANTA FE', $match['calle']['nombre']);
        $this->assertSame(-34.58, $match['ubicacion']['lat']);
    }
}
