// Original Basalto effect, revision 3. See PROVENANCE.md.
// Simulates tritanopia (no blue cones) for demonstration: the Machado, Oliveira and
// Fernandes (2009) severity-1.0 matrix in linear RGB. Mix blends with the original.
uniform float BasaltoTritanSimulationMix = 1.000000;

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
    float3 linearColor = pow(color.rgb, 2.2);
    float3 simulated = saturate(float3(
        dot(linearColor, float3(1.255528, -0.076749, -0.178779)),
        dot(linearColor, float3(-0.078411, 0.930809, 0.147602)),
        dot(linearColor, float3(0.004733, 0.691367, 0.303900))));
    color.rgb = lerp(color.rgb, pow(simulated, 1.0 / 2.2), BasaltoTritanSimulationMix);
    return color;
}

technique BasaltoTritanSimulation
{
    pass
    {
        VertexCount = 3;
        VertexShader = BasaltoVS;
        PixelShader = BasaltoPS;
    }
}
