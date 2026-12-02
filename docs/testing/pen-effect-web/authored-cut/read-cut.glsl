/** @resolution */ uniform vec2 viewportSize;
/** @content */ uniform sampler2D previousCut;

void main() {
    vec4 src = texture2D(previousCut, gl_FragCoord.xy / viewportSize);
    float throughPrior = (src.g > 0.45) ? 1.0 : 0.0;
    gl_FragColor = vec4(throughPrior, 0.2, 0.75, src.a);
}
