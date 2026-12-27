//! The site, embedded at compile time. No build step; the only third-party requests are map backgrounds.

/// `connect-src`/`img-src` list the map background hosts (vector tiles, aerial photos, terrain); everything
/// else is served from here. Inline styles are what the map library sets on its own elements.
pub const APP_CSP: &str = "default-src 'self'; \
    connect-src 'self' blob: https://tiles.openfreemap.org https://basemap.nationalmap.gov https://s3.amazonaws.com; \
    img-src 'self' data: blob:; media-src 'self' blob:; worker-src 'self' blob:; style-src 'self' 'unsafe-inline'; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const JSON: &str = "application/json";

macro_rules! files {
    ($path:expr; $($name:literal => $type:expr),+ $(,)?) => {
        match $path {
            $($name => Some((include_bytes!(concat!("web/", $name)).as_slice(), $type)),)+
            _ => None,
        }
    };
}

/// Body and content type of a static file by its URL path (without the leading slash).
pub fn get(path: &str) -> Option<(&'static [u8], &'static str)> {
    let path = if path.is_empty() { "index.html" } else { path };
    files!(path;
        "index.html" => HTML,
        "style.css" => CSS,
        "api.js" => JS,
        "pages.js" => JS,
        "place.js" => JS,
        "plane.js" => JS,
        "start.js" => JS,
        "app.js" => JS,
        "coming.js" => JS,
        "compare.js" => JS,
        "dom.js" => JS,
        "explain.js" => JS,
        "flight.js" => JS,
        "form.js" => JS,
        "how.js" => JS,
        "hud.js" => JS,
        "library.js" => JS,
        "look.js" => JS,
        "map.js" => JS,
        "picture.js" => JS,
        "player.js" => JS,
        "possible.js" => JS,
        "together.js" => JS,
        "prefs.js" => JS,
        "profile.js" => JS,
        "relief.js" => JS,
        "card.js" => JS,
        "report.js" => JS,
        "video.js" => JS,
        "webm.js" => JS,
        "result.js" => JS,
        "scene.js" => JS,
        "scope.js" => JS,
        "spectrum.js" => JS,
        "timeline.js" => JS,
        "trace.js" => JS,
        "record.js" => JS,
        "phone.js" => JS,
        "trim.js" => JS,
        "when.js" => JS,
        "several.js" => JS,
        "files.js" => JS,
        "samples/basemap.json" => JSON,
        "samples/states.json" => JSON,
        "samples/two-passes.json" => JSON,
        "samples/one-pass.json" => JSON,
        "samples/wrong-hour.json" => JSON,
        "samples/one-pass-trace.json" => JSON,
        "samples/two-passes-trace.json" => JSON,
        "samples/plane.json" => JSON,
        "samples/plane.mp3" => "audio/mpeg",
        "samples/two-passes.jpg" => "image/jpeg",
        "samples/one-pass.jpg" => "image/jpeg",
        "samples/wrong-hour.jpg" => "image/jpeg",
        "samples/two-passes.mp3" => "audio/mpeg",
        "samples/one-pass.mp3" => "audio/mpeg",
        "vendor/maplibre-gl-csp.js" => JS,
        "vendor/maplibre-gl-csp-worker.js" => JS,
        "vendor/maplibre-gl.css" => CSS,
        "vendor/barlow-latin-400-normal.woff2" => "font/woff2",
        "vendor/barlow-latin-500-normal.woff2" => "font/woff2",
        "vendor/barlow-latin-600-normal.woff2" => "font/woff2",
        "vendor/barlow-condensed-latin-600-normal.woff2" => "font/woff2",
    )
}
