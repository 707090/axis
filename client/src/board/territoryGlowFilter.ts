import { Filter, type Filter as PixiFilter, type Graphics } from 'pixi.js'

const VERTEX = `
in vec2 aPosition;
out vec2 vTextureCoord;
out vec2 vWorldPos;

uniform vec4 uInputSize;
uniform vec4 uOutputFrame;
uniform vec4 uOutputTexture;

vec4 filterVertexPosition(void) {
    vec2 position = aPosition * uOutputFrame.zw + uOutputFrame.xy;
    position.x = position.x * (2.0 / uOutputTexture.x) - 1.0;
    position.y = position.y * (2.0 * uOutputTexture.z / uOutputTexture.y) - uOutputTexture.z;
    return vec4(position, 0.0, 1.0);
}

vec2 filterTextureCoord(void) {
    return aPosition * (uOutputFrame.zw * uInputSize.zw);
}

void main(void) {
    gl_Position = filterVertexPosition();
    vTextureCoord = filterTextureCoord();
    vWorldPos = aPosition * uOutputFrame.zw + uOutputFrame.xy;
}
`

const FRAGMENT = `
in vec2 vTextureCoord;
in vec2 vWorldPos;
out vec4 finalColor;

uniform sampler2D uTexture;
uniform vec2 uMouse;
uniform float uRadius;
uniform float uStrength;
uniform vec3 uGlowColor;

void main(void) {
    vec4 color = texture(uTexture, vTextureCoord);
    float dist = distance(vWorldPos, uMouse);
    float t = clamp(dist / max(uRadius, 0.0001), 0.0, 1.0);
    float falloff = 1.0 - smoothstep(0.0, 1.0, t);
    falloff *= falloff;
    vec3 lit = color.rgb * (1.0 + 0.35 * uStrength * falloff);
    vec3 glow = uGlowColor * (uStrength * falloff * color.a);
    finalColor = vec4(lit + glow * 0.45, color.a);
}
`

const OFFSCREEN = -10000

type GlowUniforms = {
  uMouse: Float32Array
  uRadius: number
  uStrength: number
  uGlowColor: Float32Array
}

function uniformsOf(filter: PixiFilter): GlowUniforms {
  return filter.resources.glowUniforms.uniforms as GlowUniforms
}

/**
 * WebGL filter that brightens pixels of one territory near the pointer.
 * Bind it to the hovered Graphics so the halo cannot cross borders.
 */
export function createTerritoryGlowFilter(): PixiFilter {
  return Filter.from({
    gl: {
      vertex: VERTEX,
      fragment: FRAGMENT,
      name: 'territory-mouse-glow',
    },
    resources: {
      glowUniforms: {
        uMouse: { value: new Float32Array([OFFSCREEN, OFFSCREEN]), type: 'vec2<f32>' },
        uRadius: { value: 120, type: 'f32' },
        uStrength: { value: 0.75, type: 'f32' },
        uGlowColor: { value: new Float32Array([1.0, 0.94, 0.7]), type: 'vec3<f32>' },
      },
    },
    padding: 0,
    antialias: 'inherit',
    resolution: 'inherit',
  })
}

export function setGlowPointer(filter: PixiFilter, x: number, y: number): void {
  const mouse = uniformsOf(filter).uMouse
  mouse[0] = x
  mouse[1] = y
}

export function clearGlowPointer(filter: PixiFilter): void {
  setGlowPointer(filter, OFFSCREEN, OFFSCREEN)
}

export function setGlowRadius(filter: PixiFilter, radius: number): void {
  uniformsOf(filter).uRadius = radius
}

/**
 * Attach the glow to a single Graphics (the hovered territory).
 * Neighboring territories are not in that object's filter texture, so the
 * halo cannot bleed across borders.
 */
export function bindGlowFilter(
  filter: PixiFilter,
  previous: Graphics | null,
  next: Graphics | null,
): Graphics | null {
  if (previous === next) return next
  if (previous) previous.filters = null
  if (next) next.filters = [filter]
  return next
}

/** Keep the halo a similar fraction of the board as the canvas resizes. */
export function glowRadiusForView(width: number, height: number): number {
  return Math.max(72, Math.min(width, height) * 0.16)
}
