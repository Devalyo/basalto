// Original Basalto effect, retuned in revision 3. See PROVENANCE.md.
// Color-buffer only. Scalar controls apply on next launch.
uniform float BasaltoScanlinesStrength = 0.350000;
uniform float BasaltoScanlinesSpacing = 3.000000;

texture2D BasaltoBackBuffer : COLOR;
sampler2D BasaltoSampler
{
    Texture = BasaltoBackBuffer;
    AddressU = CLAMP;
    AddressV = CLAMP;
    MagFilter = LINEAR;
    MinFilter = LINEAR;
};

void BasaltoVS(uint id : SV_VertexID, out float4 position : SV_Position, out float2 uv : TEXCOORD0)
{
    uv = float2((id == 2) ? 2.0 : 0.0, (id == 1) ? 2.0 : 0.0);
    position = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
}

float4 BasaltoPS(float4 position : SV_Position, float2 uv : TEXCOORD0) : SV_Target
{
    float4 color = tex2D(BasaltoSampler, uv);
    float line = 0.5 + 0.5 * cos(position.y * 6.2831853 / BasaltoScanlinesSpacing);
    color.rgb *= 1.0 - BasaltoScanlinesStrength * line;
    return color;
}

technique BasaltoScanlines
{
    pass
    {
        VertexCount = 3;
        VertexShader = BasaltoVS;
        PixelShader = BasaltoPS;
    }
}

