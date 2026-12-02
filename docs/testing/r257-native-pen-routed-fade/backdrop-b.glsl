/** @resolution */ uniform vec2 viewportSize;
/** @backdrop */ uniform sampler2D lowerScene;

void main() {
    vec4 src = texture2D(lowerScene, gl_FragCoord.xy / viewportSize);
    // Only B's blue board clears this contrast threshold. The window's stage,
    // A's board and a transparent Object scratch cannot serve as the source.
    float pass = (src.a > 0.98 && src.b - src.r > 0.10) ? 1.0 : 0.0;
    gl_FragColor = vec4(pass, pass * 0.5, 0.0, pass);
}
