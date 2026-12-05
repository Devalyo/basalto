// Original Basalto effect, retuned in revision 3. See PROVENANCE.md.
// Color-buffer only. Scalar controls apply on next launch.
uniform float BasaltoGrainStrength = 0.080000;
uniform int BasaltoGrainFrame < source = "framecount"; >;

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
    float2 seed = floor(position.xy) + float(BasaltoGrainFrame % 64) * float2(37.0, 17.0);
    float noise = frac(sin(dot(seed, float2(12.9898, 78.233))) * 43758.5453) - 0.5;
    color.rgb = saturate(color.rgb + noise * BasaltoGrainStrength);
    return color;
}

technique BasaltoGrain
{
    pass
    {
        VertexCount = 3;
        VertexShader = BasaltoVS;
        PixelShader = BasaltoPS;
    }
}

