// What the graphics card does with a picture: its size, then the screen it is shown on.
// size: dots of the picture, and of its place in the window. cells: dots of the console. glass: how much the tube bends.
sampler2D picture : register(s0);
float4 size : register(c0);
float4 cells : register(c1);
float4 glass : register(c2);

void place(inout float4 at : POSITION, inout float2 uv : TEXCOORD0) { at.w = 1; }

// Large dots stay sharp, only their edges are mixed.
float3 sharp(float2 uv) {
    float2 p = uv * size.xy - 0.5, i = floor(p);
    float2 f = saturate((p - i - 0.5) * max(size.zw / size.xy, 1) + 0.5);
    return tex2Dlod(picture, float4((i + f + 0.5) / size.xy, 0, 0)).rgb;
}
float4 dots(float2 uv : TEXCOORD0) : COLOR { return float4(sharp(uv), 1); }

// Thin dark lines between the dots.
float4 grid(float2 uv : TEXCOORD0) : COLOR {
    float2 last = floor((uv + 1 / size.zw) * cells.xy) - floor(uv * cells.xy);
    float dim = 1 - 0.3125 * saturate(max(last.x, last.y)) * saturate(size.w - 3 * cells.y + 1);
    return float4(sharp(uv) * dim, 1);
}

// Over the picture: messages. What is clear says so in its first byte.
float4 over(float2 uv : TEXCOORD0) : COLOR { float4 c = tex2Dlod(picture, float4(uv, 0, 0)); return float4(c.rgb, 1 - c.a); }

// Light adds up; colours as they are written do not.
float3 light(float2 uv) { float3 c = tex2Dlod(picture, float4(uv, 0, 0)).rgb; return c * c; }

// What a line gives at a distance of its middle: it swells with the light.
float3 beam(float u, float line_, float far) {
    float3 l = light(float2(u, (line_ + 0.5) / cells.y));
    float3 wide = 0.24 + 0.20 * sqrt(l), d = far / wide;
    return l * exp(-0.5 * d * d) * 0.72 / (0.55 + 0.45 * wide / 0.24);
}
// Five dots side by side, the farther the weaker.
float3 row(float2 p, float2 far, float y) {
    p.y += y * far.y;
    float2 x = float2(far.x, 0);
    return light(p) + (light(p - x) + light(p + x)) * 0.80 + (light(p - 2 * x) + light(p + 2 * x)) * 0.41;
}

// A tube: lines that swell with the light, three colours side by side, a glow, and a rounded glass.
float4 tube(float2 uv : TEXCOORD0) : COLOR {
    float2 c = uv * 2 - 1;
    c += c * c.yx * c.yx * float2(0.028, 0.042) * glass.x;
    float2 p = c * 0.5 + 0.5;
    // The edge of the glass, and its shade in the corners.
    float2 border = saturate((1 - abs(c)) * size.zw * 0.5 / 1.5);
    float edge = lerp(1, border.x * border.y, glass.x);
    float2 q = p * (1 - p);
    edge *= lerp(1, saturate(pow(max(q.x * q.y * 16, 0), 0.12)), glass.x);

    float y = p.y * cells.y - 0.5, line_ = floor(y), f = y - line_;
    float tall = size.w / cells.y;
    // Too small for lines to be seen: none.
    float seen = saturate(tall - 1.5);
    // Sideways, half way between sharp and smooth.
    float x = p.x * size.x - 0.5, ix = floor(x);
    float fx = saturate((x - ix - 0.5) * 1.6 + 0.5);
    float u = (ix + fx + 0.5) / size.x;
    float3 sum = beam(u, line_ - 1, f + 1) + beam(u, line_, f) + beam(u, line_ + 1, f - 1) + beam(u, line_ + 2, f - 2);
    float3 plain = light(p);
    float3 all = lerp(plain, sum * 1.55, seen);
    // The glow: light of the dots around, far weaker.
    float2 dot_ = 1.5 / cells.xy;
    float3 glow = row(p, dot_, 0) + (row(p, dot_, -1) + row(p, dot_, 1)) * 0.80 + (row(p, dot_, -2) + row(p, dot_, 2)) * 0.41;
    all += glow * 0.0125;
    // Red, green and blue strips, as bright as without them on the whole.
    float strip = floor(uv.x * size.z);
    float third = strip - 3 * floor(strip / 3);
    float3 mask = 0.91 + 0.27 * saturate(1 - abs(third - float3(0, 1, 2)));
    all *= lerp(1, mask, saturate(tall - 2.5));
    return float4(sqrt(saturate(all)) * edge, 1);
}
