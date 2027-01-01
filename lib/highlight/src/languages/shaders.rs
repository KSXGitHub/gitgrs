//! Languages for shaders, solids and statistics.

use super::parts::{C_COMMENT, CALL, DIRECTIVE, NUMBER, TEXT};
use crate::language::{Class, Language, Rule};

pub(super) const HLSL: Language = Language {
    name: "HLSL",
    files: "hlsl hlsli fx fxh cginc cg compute shader usf ush",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        DIRECTIVE,
        TEXT,
        Rule::Groups(
            &[Class::Keyword, Class::Type],
            r"\b(struct|cbuffer|tbuffer|class|interface|namespace)\s+(\w+)",
        ),
        Rule::Match(
            Class::Type,
            r"\b(?:bool|int|uint|dword|half|float|double|fixed|real|min16float|min10float|min16int|min12int|min16uint|(?:int|uint|float)(?:16|32|64)_t)(?:[1-4](?:x[1-4])?)?\b",
        ),
        Rule::Match(
            Class::Type,
            r"\b(?:void|string|matrix|vector|(?:RW|Append|Consume|RasterizerOrdered)?(?:Structured|ByteAddress)?Buffer|(?:RW|RasterizerOrdered)?Texture(?:1D|2D|3D|Cube|2DMS)(?:Array)?|sampler(?:1D|2D|3D|CUBE)?|Sampler(?:Comparison)?State|ConstantBuffer|RaytracingAccelerationStructure|RayDesc|RayQuery)\b",
        ),
        Rule::Words(
            Class::Keyword,
            "break case cbuffer centroid class const continue default discard do else extern \
             for groupshared if in inline inout interface line lineadj linear namespace \
             nointerpolation noperspective out packoffset point precise register return \
             row_major column_major sample shared snorm static struct switch tbuffer technique \
             technique10 technique11 triangle triangleadj typedef uniform unorm unsigned \
             volatile while",
        ),
        Rule::Words(
            Class::Keyword,
            "Shader Properties SubShader Pass Tags LOD Cull ZWrite ZTest ZClip Blend BlendOp \
             ColorMask Offset Stencil Fallback FallBack CustomEditor Category UsePass GrabPass \
             Name AlphaToMask HLSLPROGRAM HLSLINCLUDE ENDHLSL CGPROGRAM CGINCLUDE ENDCG",
        ),
        Rule::Match(
            Class::Constant,
            r"\b(?:SV_\w+|(?:POSITION|NORMAL|TANGENT|BINORMAL|COLOR|TEXCOORD|PSIZE)[0-9]*|true|false|NULL)\b",
        ),
        CALL,
        NUMBER,
    ],
};

pub(super) const OPENSCAD: Language = Language {
    name: "OpenSCAD",
    files: "scad",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        TEXT,
        Rule::Groups(
            &[Class::Keyword, Class::Text],
            r"\b(include|use)\s*(<[^>\n]*>)",
        ),
        Rule::Match(Class::Variable, r"\$[a-z]\w*"),
        Rule::Words(
            Class::Keyword,
            "module function if else for intersection_for let each assert echo",
        ),
        Rule::Words(Class::Constant, "true false undef PI"),
        CALL,
        NUMBER,
    ],
};

pub(super) const STAN: Language = Language {
    name: "Stan",
    files: "stan stanfunctions",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        DIRECTIVE,
        TEXT,
        Rule::Groups(
            &[Class::Keyword],
            r"^\s*((?:transformed\s+)?(?:data|parameters)|functions|model|generated\s+quantities)\s*(?:\{|$|\n)",
        ),
        Rule::Words(
            Class::Keyword,
            "for in while if else return break continue print reject fatal_error target lower \
             upper offset multiplier data profile",
        ),
        Rule::Words(
            Class::Type,
            "array cholesky_factor_corr cholesky_factor_cov complex complex_matrix \
             complex_row_vector complex_vector corr_matrix cov_matrix int matrix ordered \
             positive_ordered real row_vector simplex sum_to_zero_vector tuple unit_vector \
             vector void",
        ),
        CALL,
        NUMBER,
    ],
};
