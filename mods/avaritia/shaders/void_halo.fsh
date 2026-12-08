#version 330

#include <minecraft:dynamictransforms.glsl>

uniform sampler2D haloTexture;

in vec2 texCoord0;
in vec4 vertexColor;

out vec4 fragColor;

void main() {
    fragColor = texture(haloTexture, texCoord0) * vertexColor * ColorModulator;
}
