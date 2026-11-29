/** @resolution */ uniform vec2 viewportSize;
/** @content */ uniform sampler2D objectInk;

void main() {
    vec4 src = texture2D(objectInk, gl_FragCoord.xy / viewportSize);
    gl_FragColor = vec4(0.0, 1.0, 0.0, src.a);
}
