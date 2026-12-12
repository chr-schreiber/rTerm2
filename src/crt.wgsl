// rterm2: CRT-Filter. Bearbeitet das fertige Bild nach: gewölbtes Glas, Farbsäume,
// Leuchten, Scanlines, dunklere Ecken. Ein Dreieck über den ganzen Bildschirm.
// Beim Umschalten geht die Röhre an bzw. aus wie ein alter Fernseher (`tube`, siehe crt.rs).

struct Crt {
    screen: vec2<f32>,   // Bildgröße in Pixeln
    curvature: f32,
    scanlines: f32,
    glow: f32,
    period: f32,         // Abstand der Scanlines in Pixeln
    amount: f32,         // Anteil des Filters: 1 = voll, 0 = Bild ohne Filter (Ausblenden)
    _pad: f32,
    tube: vec4<f32>,     // Röhre: Breite, Höhe des Bildes (Anteil), Aufleuchten, Helligkeit
};

@group(0) @binding(0) var<uniform> crt: Crt;
@group(0) @binding(1) var frame: texture_2d<f32>;
@group(0) @binding(2) var frame_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    // (0,0) (2,0) (0,2): ein Dreieck, das den Bildschirm überdeckt
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var out: VsOut;
    out.pos = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

// Gleiche Formel wie crt::source_pos (Maus)
fn distort(uv: vec2<f32>) -> vec2<f32> {
    let c = uv * 2.0 - 1.0;
    let d = c * (vec2<f32>(1.0) + crt.curvature * c.yx * c.yx);
    return d * 0.5 + 0.5;
}

fn tap(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(frame, frame_sampler, uv, 0.0).rgb;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let screen_uv = distort(in.uv);
    // Röhre an/aus: das Bild ist zur Mitte hin gestaucht (Linie, Punkt)
    let squash = max(crt.tube.xy, vec2<f32>(0.0005));
    let uv = (screen_uv - 0.5) / squash + 0.5;
    let px = 1.0 / crt.screen;

    // Farbsäume: Rot und Blau zum Rand hin leicht versetzt
    let fringe = (uv - 0.5) * px * 2.0;
    var color = vec3<f32>(tap(uv + fringe).r, tap(uv).g, tap(uv - fringe).b);

    // Leuchten: weicher Schein aus acht Nachbarpunkten
    let r = px * 2.5;
    var halo = tap(uv + vec2<f32>(r.x, 0.0)) + tap(uv - vec2<f32>(r.x, 0.0))
        + tap(uv + vec2<f32>(0.0, r.y)) + tap(uv - vec2<f32>(0.0, r.y));
    halo = halo + 0.7 * (tap(uv + r) + tap(uv - r)
        + tap(uv + vec2<f32>(r.x, -r.y)) + tap(uv + vec2<f32>(-r.x, r.y)));
    halo = halo / 6.8;
    color = color + halo * crt.glow * 0.6;

    // Scanlines: jede Pixelzeile des Originals hell in der Mitte, dunkel am Rand
    let wave = cos(screen_uv.y * crt.screen.y * 6.2831853 / crt.period);
    color = color * (1.0 - crt.scanlines * (0.5 + 0.5 * wave)) * (1.0 + crt.scanlines * 0.4);

    // Dunklere Ecken
    let v = uv * (vec2<f32>(1.0) - uv);
    color = color * pow(clamp(v.x * v.y * 20.0, 0.0, 1.0), 0.2);

    // Außerhalb des Glases (bzw. der Linie) schwarz, Kante leicht weich
    let size = squash * crt.screen;
    let edge = min(min(uv.x, 1.0 - uv.x) * size.x, min(uv.y, 1.0 - uv.y) * size.y);
    let inside = clamp(edge, 0.0, 1.0);
    color = color * inside;

    // Röhre: das Bild leuchtet weiß auf, Linie und Punkt glimmen nach außen
    let bright = crt.tube.z;
    color = mix(color, vec3<f32>(1.0), clamp(bright, 0.0, 1.0) * inside);
    let outside = max(abs(screen_uv - 0.5) - squash * 0.5, vec2<f32>(0.0)) * crt.screen;
    let halo_glow = bright * exp(-length(outside) / (4.0 * crt.period));
    color = color + vec3<f32>(0.85, 0.92, 1.0) * halo_glow * (1.0 - inside);

    // Zum Schluss des Ausschaltens: das Bild ohne Filter (ungewölbt, ohne Scanlines) blendet
    // aus dem Schwarz auf – das letzte Bild gleicht dem ohne Filter, es gibt keinen Sprung
    color = mix(tap(in.uv), color, crt.amount);
    color = color * crt.tube.w;

    return vec4<f32>(color, 1.0);
}
