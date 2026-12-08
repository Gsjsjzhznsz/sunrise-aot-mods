#version 330

#include <minecraft:dynamictransforms.glsl>
#include <minecraft:projection.glsl>

in vec3 Position;
in vec4 Color;

out vec4 vertexColor;

void main() {
    gl_Position = ProjMat * (ModelViewMat * vec4(Position, 1.0));
    vertexColor = Color;
}
