// Character grid -> pixels, mirroring animated-space-background's CPU rasterizer:
// background, then every glyph that can touch this pixel (3x3 neighbouring
// cells, row-major order) blended by its coverage. Compile with
//   qsb --glsl "300es,150,330" --hlsl 50 --msl 12 -o ascii.frag.qsb ascii.frag
#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
};

layout(binding = 1) uniform sampler2D gridTex;
layout(binding = 2) uniform sampler2D atlasTex;

int meta(int i) {
    ivec3 b = ivec3(texelFetch(atlasTex, ivec2(i, 0), 0).rgb * 255.0 + 0.5);
    return b.r * 65536 + b.g * 256 + b.b;
}

const vec3 BG = vec3(15.0, 14.0, 20.0) / 255.0;

void main() {
    ivec2 cell = ivec2(meta(0), meta(1));
    ivec2 over = ivec2(meta(2), meta(3));
    ivec2 org = ivec2(meta(4), meta(5));
    ivec2 cells = ivec2(meta(6), meta(7));
    ivec2 tile = ivec2(meta(8), meta(9));
    vec2 size = vec2(float(meta(10)), float(meta(11)));

    // Pixel position in the published layout (scales if sizes differ).
    ivec2 rel = ivec2(floor(qt_TexCoord0 * size)) - org;
    ivec2 c0 = ivec2(floor(vec2(rel) / vec2(cell)));
    vec3 dst = BG;
    for (int dr = -1; dr <= 1; ++dr) {
        for (int dc = -1; dc <= 1; ++dc) {
            ivec2 nc = c0 + ivec2(dc, dr);
            if (any(lessThan(nc, ivec2(0))) || any(greaterThanEqual(nc, cells)))
                continue;
            vec3 info = texelFetch(gridTex, ivec2(nc.x * 2 + 1, nc.y), 0).rgb;
            int gi = int(info.r * 255.0 + 0.5) / 16;
            if (gi == 0)
                continue;
            ivec2 local = rel - nc * cell + over;
            if (any(lessThan(local, ivec2(0))) || any(greaterThanEqual(local, tile)))
                continue;
            float cov = texelFetch(atlasTex, ivec2(gi * tile.x + local.x, 1 + local.y), 0).r;
            vec3 col = texelFetch(gridTex, ivec2(nc.x * 2, nc.y), 0).rgb;
            dst = mix(dst, col, cov);
        }
    }
    fragColor = vec4(dst, 1.0) * qt_Opacity;
}
