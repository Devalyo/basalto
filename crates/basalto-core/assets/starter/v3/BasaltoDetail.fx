// Original Basalto effect, retuned in revision 3. See PROVENANCE.md.
// Color-buffer only. Scalar controls apply on next launch.
uniform float BasaltoDetailStrength = 0.800000;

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
    float2 pixel = float2(BUFFER_RCP_WIDTH, BUFFER_RCP_HEIGHT);
    float3 neighbours = tex2D(BasaltoSampler, uv + float2(pixel.x, 0)).rgb + tex2D(BasaltoSampler, uv - float2(pixel.x, 0)).rgb + tex2D(BasaltoSampler, uv + float2(0, pixel.y)).rgb + tex2D(BasaltoSampler, uv - float2(0, pixel.y)).rgb;
    color.rgb = saturate(color.rgb + BasaltoDetailStrength * (color.rgb - neighbours * 0.25));
    return color;
}

technique BasaltoDetail
{
    pass
    {
        VertexCount = 3;
        VertexShader = BasaltoVS;
        PixelShader = BasaltoPS;
    }
}

