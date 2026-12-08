// SPDX-License-Identifier: LGPL-3.0-or-later
// Ported to GLSL 330 core for Sunrise from GTNHLib's universium.vert
// (https://github.com/GTNewHorizons/GTNHLib, tag 0.11.58, commit a90503090dc93af9d0c5c58cb0d20c611c815a18,
// assets/gtnhlib/shaders/avaritia/universium.vert), originally derived from Avaritia.
// Licensed under the GNU Lesser General Public License, version 3 (see LICENSE-LGPL-3.0).

#version 330

#include <minecraft:dynamictransforms.glsl>
#include <minecraft:projection.glsl>

in vec3 Position;
in vec2 UV0;
in vec4 Color;

out vec2 texCoord0;
out vec4 vertexColor;
out vec3 ecPosition;

void main() {
    vec4 viewPos = ModelViewMat * vec4(Position, 1.0);
    gl_Position = ProjMat * viewPos;
    texCoord0 = UV0;
    vertexColor = Color;
    ecPosition = viewPos.xyz;
}
