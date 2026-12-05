// Basalto controlled test fixture.
// Standalone: no includes, external textures, depth buffer, or runtime uniforms.

texture2D BasaltoBackBuffer : COLOR;

sampler2D BasaltoBackBufferSampler
{
    Texture = BasaltoBackBuffer;
    AddressU = CLAMP;
    AddressV = CLAMP;
    MagFilter = LINEAR;
    MinFilter = LINEAR;
};

void BasaltoFullscreenVS(
    uint id : SV_VertexID,
    out float4 position : SV_Position,
    out float2 texcoord : TEXCOORD0)
{
    texcoord.x = (id == 2) ? 2.0 : 0.0;
    texcoord.y = (id == 1) ? 2.0 : 0.0;
    position = float4(texcoord * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
}

float4 BasaltoMonochromePS(
    float4 position : SV_Position,
    float2 texcoord : TEXCOORD0) : SV_Target
{
    float4 color = tex2D(BasaltoBackBufferSampler, texcoord);
    float luminance = dot(color.rgb, float3(0.2126, 0.7152, 0.0722));
    float3 monochrome = float3(luminance, luminance, luminance);
    return float4(lerp(color.rgb, monochrome, 0.85), color.a);
}

technique BasaltoMonochrome < enabled = true; >
{
    pass
    {
        VertexCount = 3;
        VertexShader = BasaltoFullscreenVS;
        PixelShader = BasaltoMonochromePS;
    }
}
