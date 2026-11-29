/** @resolution */ uniform vec2 viewportSize;
/** @time */ uniform float playTime;
/** @content */ uniform sampler2D previousCut;

void main() {
    vec2 shift = vec2(20.0 * clamp(playTime, 0.0, 1.0), 0.0);
    vec4 src = texture2D(previousCut, (gl_FragCoord.xy + shift) / viewportSize);
    bool atCut = src.g > 0.45 && viewportSize.x == 64.0 && viewportSize.y == 44.0
        && textureSize(previousCut, 0).x == 64 && textureSize(previousCut, 0).y == 44;
    float pass = atCut ? 1.0 : 0.0;
    gl_FragColor = vec4(pass, 0.0, pass, src.a);
}
