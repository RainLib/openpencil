#version 100
precision highp float;
/** @resolution */
uniform vec2 dims;
/** @label Gate @default false */
uniform bool gate;
/** @label Steps @default 1 */
uniform int steps;
uniform sampler2D scene;

void main() {
  vec2 uv = gl_FragCoord.xy / dims;
  vec4 inputPixel = texture2D(scene, uv);
  gl_FragColor = vec4(inputPixel.r, uv.y, gate ? float(steps) / 10.0 : 0.0, 1.0);
}
