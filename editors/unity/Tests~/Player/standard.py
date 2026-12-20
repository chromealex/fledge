"""Adapt bindings of the generated Fledge fragment to the built-in forward renderer."""
from pathlib import Path
import subprocess
import sys

source = Path(__file__).with_name("metallic.fdg")
hlsl = subprocess.check_output([sys.argv[1], "shader", str(source), "--target", "hlsl",
                                "--entry", "metallic_pass"], text=True)
fragment = hlsl[hlsl.index("struct FragmentInput_metallic_pass"):]
for binding, unity in [
    ("metallic_pass_pixels.Sample(metallic_pass_filtering, ", "tex2D(_MainTex, "),
    ("metallic_pass_sunlight", "_WorldSpaceLightPos0.xyz"),
    ("metallic_pass_radiance", "_LightColor0.rgb"),
    ("metallic_pass_gloss", "_Glossiness"),
    ("metallic_pass_metallic", "_Metallic"),
    ("metallic_pass_tint", "_Color"),
]:
    if binding not in fragment:
        raise ValueError(f"Unexpected shader binding: {binding}")
    fragment = fragment.replace(binding, unity)

Path(sys.argv[2]).write_text("""Shader "Fledge/MetallicDirect" {
Properties {
    _Color("Color", Color) = (1,1,1,1)
    _MainTex("Albedo", 2D) = "white" {}
    [Gamma] _Metallic("Metallic", Range(0,1)) = 0
    _Glossiness("Smoothness", Range(0,1)) = 0.5
}
SubShader {
    Tags { "RenderType"="Opaque" }
    Pass {
        Tags { "LightMode"="ForwardBase" }
        CGPROGRAM
        #pragma target 3.0
        #pragma vertex vert
        #pragma fragment frag
        #include "UnityCG.cginc"
        #include "Lighting.cginc"

        sampler2D _MainTex;
        float4 _MainTex_ST, _Color;
        float _Metallic, _Glossiness;

        struct Varyings {
            float4 position : SV_POSITION;
            float2 uv : TEXCOORD0;
            float3 normal : TEXCOORD1;
            float3 view : TEXCOORD2;
        };
        Varyings vert(appdata_base input) {
            Varyings o;
            o.position = UnityObjectToClipPos(input.vertex);
            o.uv = TRANSFORM_TEX(input.texcoord, _MainTex);
            o.normal = UnityObjectToWorldNormal(input.normal);
            o.view = WorldSpaceViewDir(input.vertex);
            return o;
        }
""" + fragment + """
        float4 frag(Varyings input) : SV_Target {
            FragmentInput_metallic_pass p;
            p.uv_1 = input.uv;
            p.surf_1 = input.normal;
            p.eye_1 = input.view;
            return metallic_pass(p);
        }
        ENDCG
    }
}
}
""")
