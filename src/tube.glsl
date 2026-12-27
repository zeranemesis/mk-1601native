// What the graphics card does with a picture: tube.hlsl, in the language of OpenGL. PROGRAM is the one to make.
// known: size of the picture, and of its place in the window; dots of the console, how much the tube bends;
// then the place itself: left, top, and the height of the window.
uniform sampler2D picture0;
uniform vec4 known[3];
out vec4 made_;
vec4 size = known[0];
vec2 cells = known[1].xy;
float glass = known[1].z;

float sat(float v) { return clamp(v, 0.0, 1.0); }
vec3 look(vec2 uv) { return textureLod(picture0, uv, 0.0).rgb; }

// Large dots stay sharp, only their edges are mixed.
vec3 sharp(vec2 uv) {
    vec2 p = uv * size.xy - 0.5, i = floor(p);
    vec2 f = clamp((p - i - 0.5) * max(size.zw / size.xy, 1.0) + 0.5, 0.0, 1.0);
    return look((i + f + 0.5) / size.xy);
}
vec4 dots(vec2 uv) { return vec4(sharp(uv), 1); }

// Thin dark lines between the dots.
vec4 grid(vec2 uv) {
    vec2 last = floor((uv + 1.0 / size.zw) * cells) - floor(uv * cells);
    float dim = 1.0 - 0.3125 * sat(max(last.x, last.y)) * sat(size.w - 3.0 * cells.y + 1.0);
    return vec4(sharp(uv) * dim, 1);
}

// Over the picture: messages. What is clear says so in its first byte.
vec4 over(vec2 uv) { vec4 c = textureLod(picture0, uv, 0.0); return vec4(c.rgb, 1.0 - c.a); }

// Light adds up; colours as they are written do not.
vec3 light(vec2 uv) { vec3 c = look(uv); return c * c; }

// What a line gives at a distance of its middle: it swells with the light.
vec3 beam(float u, float line, float far) {
    vec3 l = light(vec2(u, (line + 0.5) / cells.y));
    vec3 wide = 0.24 + 0.20 * sqrt(l), d = far / wide;
    return l * exp(-0.5 * d * d) * 0.72 / (0.55 + 0.45 * wide / 0.24);
}
// Five dots side by side, the farther the weaker.
vec3 row(vec2 p, vec2 far, float y) {
    p.y += y * far.y;
    vec2 x = vec2(far.x, 0);
    return light(p) + (light(p - x) + light(p + x)) * 0.80 + (light(p - 2.0 * x) + light(p + 2.0 * x)) * 0.41;
}

// A tube: lines that swell with the light, three colours side by side, a glow, and a rounded glass.
vec4 tube(vec2 uv) {
    vec2 c = uv * 2.0 - 1.0;
    c += c * c.yx * c.yx * vec2(0.028, 0.042) * glass;
    vec2 p = c * 0.5 + 0.5;
    // The edge of the glass, and its shade in the corners.
    vec2 border = clamp((1.0 - abs(c)) * size.zw * 0.5 / 1.5, 0.0, 1.0);
    float edge = mix(1.0, border.x * border.y, glass);
    vec2 q = p * (1.0 - p);
    edge *= mix(1.0, sat(pow(max(q.x * q.y * 16.0, 0.0), 0.12)), glass);

    float y = p.y * cells.y - 0.5, line = floor(y), f = y - line;
    float tall = size.w / cells.y;
    // Too small for lines to be seen: none.
    float seen = sat(tall - 1.5);
    // Sideways, half way between sharp and smooth.
    float x = p.x * size.x - 0.5, ix = floor(x);
    float fx = sat((x - ix - 0.5) * 1.6 + 0.5);
    float u = (ix + fx + 0.5) / size.x;
    vec3 sum = beam(u, line - 1.0, f + 1.0) + beam(u, line, f) + beam(u, line + 1.0, f - 1.0) + beam(u, line + 2.0, f - 2.0);
    vec3 plain = light(p);
    vec3 all_ = mix(plain, sum * 1.55, seen);
    // The glow: light of the dots around, far weaker.
    vec2 dot_ = 1.5 / cells;
    vec3 glow = row(p, dot_, 0.0) + (row(p, dot_, -1.0) + row(p, dot_, 1.0)) * 0.80 + (row(p, dot_, -2.0) + row(p, dot_, 2.0)) * 0.41;
    all_ += glow * 0.0125;
    // Red, green and blue strips, as bright as without them on the whole.
    float strip = floor(uv.x * size.z);
    float third = strip - 3.0 * floor(strip / 3.0);
    vec3 mask = 0.91 + 0.27 * clamp(1.0 - abs(third - vec3(0, 1, 2)), 0.0, 1.0);
    all_ *= mix(vec3(1), mask, sat(tall - 2.5));
    return vec4(sqrt(clamp(all_, 0.0, 1.0)) * edge, 1);
}

// The screen of OpenGL starts at the bottom.
void main() { made_ = PROGRAM(vec2(gl_FragCoord.x - known[2].x, known[2].z - gl_FragCoord.y - known[2].y) / size.zw); }
