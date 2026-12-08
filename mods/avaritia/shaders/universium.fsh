// SPDX-License-Identifier: LGPL-3.0-or-later
// Ported to GLSL 330 core for Sunrise from GTNHLib's universium.frag
// (https://github.com/GTNewHorizons/GTNHLib, tag 0.11.58, commit a90503090dc93af9d0c5c58cb0d20c611c815a18,
// assets/gtnhlib/shaders/avaritia/universium.frag), originally derived from Avaritia.
// Licensed under the GNU Lesser General Public License, version 3 (see LICENSE-LGPL-3.0).

#version 330

#include <minecraft:dynamictransforms.glsl>

#define M_PI 3.1415926535897932384626433832795

const int cosmiccount = 10;
const int cosmicoutof = 101;
const float uSize = 1.0 / float(cosmiccount);

uniform sampler2D maskTexture;
uniform sampler2D cosmicTexture;

layout(std140) uniform UniversiumParams {
    vec4 lightAndTime;      // xyz = lightlevel, w = time
    vec4 cameraAndScale;    // x = yaw, y = pitch, z = externalScale, w = lightmix
    vec4 starColorMulAndOp; // xyz = starColorMultiplier, w = opacity
    vec4 starColorBase;     // xyz = starColorBase, w = unused
    vec4 bgColor;           // xyz = bgColor, w = unused
};

in vec2 texCoord0;
in vec4 vertexColor;
in vec3 ecPosition;

out vec4 fragColor;

float rand2d(vec2 x) {
    return fract(sin(mod(dot(x, vec2(12.9898, 78.233)), 3.14)) * 43758.5453);
}

mat3 rotationMatrix(vec3 axis, float angle) {
    axis = normalize(axis);
    float s = sin(angle);
    float c = cos(angle);
    float oc = 1.0 - c;

    return mat3(
        oc * axis.x * axis.x + c,           oc * axis.x * axis.y - axis.z * s,  oc * axis.z * axis.x + axis.y * s,
        oc * axis.x * axis.y + axis.z * s,  oc * axis.y * axis.y + c,           oc * axis.y * axis.z - axis.x * s,
        oc * axis.z * axis.x - axis.y * s,  oc * axis.y * axis.z + axis.x * s,  oc * axis.z * axis.z + c
    );
}

void main() {
    vec3 lightlevel = lightAndTime.xyz;
    float time = lightAndTime.w;
    float yaw = cameraAndScale.x;
    float pitch = cameraAndScale.y;
    float externalScale = max(cameraAndScale.z, 0.001);
    float lightmix = cameraAndScale.w;
    vec3 starColorMultiplier = starColorMulAndOp.xyz;
    float opacity = starColorMulAndOp.w;

    vec3 light = vertexColor.rgb * ColorModulator.rgb * lightlevel;
    vec4 mask = texture(maskTexture, texCoord0);
    float alpha = mask.a * opacity * vertexColor.a * ColorModulator.a;
    if (alpha <= 0.001) {
        discard;
    }

    float oneOverExternalScale = 1.0 / externalScale;
    int uvtiles = 16;
    float fuvtiles = float(uvtiles);

    // background color
    vec3 col = bgColor.rgb;

    // get ray from camera to fragment
    vec3 dir = normalize(-ecPosition);

    // rotate the ray to show the right bit of the sphere for the angle
    float sb = sin(pitch);
    float cb = cos(pitch);
    dir = normalize(vec3(dir.x, dir.y * cb - dir.z * sb, dir.y * sb + dir.z * cb));

    float sa = sin(-yaw);
    float ca = cos(-yaw);
    dir = normalize(vec3(dir.z * sa + dir.x * ca, dir.y, dir.z * ca - dir.x * sa));

    // draw the 16 parallax starfield layers
    for (int i = 0; i < 16; i++) {
        int mult = 16 - i;
        float fmult = float(mult);

        // get semi-random stuff
        int j = i + 7;
        float rand1 = float(j * j * 4321 + j * 8) * 2.0;
        int k = j + 1;
        float rand2 = float(k * k * k * 239 + k * 37) * 3.6;
        float rand3 = rand1 * 347.4 + rand2 * 63.4;

        // random rotation matrix by random rotation around random axis
        vec3 axis = normalize(vec3(sin(rand1), sin(rand2), cos(rand3)));

        // apply
        vec3 ray = dir * rotationMatrix(axis, mod(rand3, 2.0 * M_PI));

        // calculate the UVs from the final ray
        float rawu = 0.5 + (atan(ray.z, ray.x) / (2.0 * M_PI));
        float rawv = 0.5 + (asin(clamp(ray.y, -1.0, 1.0)) / M_PI);

        // get UV scaled for layers and offset by time
        float scale = fmult * 0.5 + 2.75;
        float u = rawu * scale * externalScale;
        float v = (rawv + time * 0.0002 * oneOverExternalScale) * scale * 0.6 * externalScale;

        // tile position of the current uv
        int tu = int(mod(floor(u * fuvtiles), fuvtiles));
        int tv = int(mod(floor(v * fuvtiles), fuvtiles));

        // get pseudorandom variants
        int symbol = int(rand2d(vec2(float(tu), float(tv) + float(i) * 10.0)) * float(cosmicoutof));
        int rotation = int(mod(float(tu * tu + tv * 3 + tu + 3 + tv * i), 8.0));
        bool flip = false;
        if (rotation >= 4) {
            rotation -= 4;
            flip = true;
        }

        // if it's an icon, then add the colour!
        if (symbol >= 0 && symbol < cosmiccount) {
            // get uv within the tile
            float ru = clamp(mod(u, 1.0) * fuvtiles - float(tu), 0.0, 1.0);
            float rv = clamp(mod(v, 1.0) * fuvtiles - float(tv), 0.0, 1.0);

            if (flip) {
                ru = 1.0 - ru;
            }

            float oru = ru;
            float orv = rv;

            // rotate uvs if necessary
            if (rotation == 1) {
                oru = 1.0 - rv;
                orv = ru;
            } else if (rotation == 2) {
                oru = 1.0 - ru;
                orv = 1.0 - rv;
            } else if (rotation == 3) {
                oru = rv;
                orv = 1.0 - ru;
            }

            // get the tile uvs in the 10-tile cosmic star strip
            float umin = float(symbol) * uSize;
            vec2 tileuv = vec2(umin + uSize * oru, orv);
            vec4 tcol = texture(cosmicTexture, tileuv);

            // set the alpha, blending out at the bunched ends
            float a = tcol.r * (0.5 + (1.0 / fmult)) * (1.0 - smoothstep(0.15, 0.48, abs(rawv - 0.5)));

            // get fancy colours
            vec3 starColor = vec3(
                mod(rand1, 29.0) / 29.0,
                mod(rand2, 35.0) / 35.0,
                mod(rand1, 17.0) / 17.0
            ) * starColorMultiplier + starColorBase.rgb;

            col = col + (starColor * a);
        }
    }

    // apply lighting
    vec3 shade = light * lightmix + vec3(1.0 - lightmix);

    fragColor = vec4(col * shade, alpha);
}
