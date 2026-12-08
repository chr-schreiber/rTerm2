// rterm2: CRT-Filter. Bearbeitet das fertige Bild nach: gewölbtes Glas, Farbsäume,
// Leuchten, Scanlines, dunklere Ecken. Ein Dreieck über den ganzen Bildschirm.

struct Crt {
    screen: vec2<f32>,   // Bildgröße in Pixeln
    curvature: f32,
    scanlines: f32,
    glow: f32,
    period: f32,         // Abstand der Scanlines in Pixeln
    _pad: vec2<f32>,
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
    let uv = distort(in.uv);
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
    let wave = cos(uv.y * crt.screen.y * 6.2831853 / crt.period);
    color = color * (1.0 - crt.scanlines * (0.5 + 0.5 * wave)) * (1.0 + crt.scanlines * 0.4);

    // Dunklere Ecken
    let v = uv * (vec2<f32>(1.0) - uv);
    color = color * pow(clamp(v.x * v.y * 20.0, 0.0, 1.0), 0.2);

    // Außerhalb des Glases schwarz, Kante leicht weich
    let edge = min(min(uv.x, 1.0 - uv.x) * crt.screen.x, min(uv.y, 1.0 - uv.y) * crt.screen.y);
    color = color * clamp(edge, 0.0, 1.0);

    return vec4<f32>(color, 1.0);
}
