// Original Basalto effect, revision 3. See PROVENANCE.md.
// Assists deuteranopia: the colour difference that viewer cannot see (original minus
// the Machado et al. 2009 simulation) is moved into channels they still separate.
uniform float BasaltoDeutanAssistStrength = 1.000000;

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
    float3 lost = linearColor - saturate(float3(
        dot(linearColor, float3(0.367322, 0.860646, -0.227968)),
        dot(linearColor, float3(0.280085, 0.672501, 0.047413)),
        dot(linearColor, float3(-0.011820, 0.042940, 0.968881))));
    float3 shift = float3(0.0, 0.7 * lost.r + lost.g, 0.7 * lost.r + lost.b);
    linearColor = saturate(linearColor + shift * BasaltoDeutanAssistStrength);
    color.rgb = pow(linearColor, 1.0 / 2.2);
    return color;
}

technique BasaltoDeutanAssist
{
    pass
    {
        VertexCount = 3;
        VertexShader = BasaltoVS;
        PixelShader = BasaltoPS;
    }
}
