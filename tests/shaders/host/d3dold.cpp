// A tiny Direct3D 11 and Direct3D 9 host for tests/shaders/fxc.sh: compiles HLSL with D3DCompile, runs it on WARP
// (Direct3D 11) or on whatever Direct3D 9 finds.
//
//   d3dold compile FILE PROFILE ENTRY                        only compile, with the errors of the compiler
//   d3dold compute FILE CS GX GY GZ  RES...                  Direct3D 11: dispatch GX*GY*GZ workgroups
//   d3dold render11 FILE VS PS W H OUT N  RES...             draw N instances of the vertices (3 without vertices:)
//   d3dold render9 FILE VS PS W H OUT N  RES...              the same with Direct3D 9; N is 1
//   OUT: one or more paths with commas between them, each an image of 4 floats per pixel
//   RES: bN=PATH | tN=PATH | uN=PATH (written back to PATH.out)   buffers, raw ones for t and u
//        cN=PATH                                             Direct3D 9: the registers from cN of both stages
//        tN=tex:W:H:L:PATH (sN in render9)                   rgba32float, L mip levels one after the other
//        tN=cube:S:L:PATH                                    for each level the faces +x -x +y -y +z -z
//        sN=smp:linear|nearest[:repeat]
//        vertices=A,B,..:PATH                                attribute i has the i-th number of floats
// Exit code 77 and a line SKIP without a device that can do it.
// Build: cl /std:c++17 /EHsc d3dold.cpp d3d11.lib d3d9.lib d3dcompiler.lib user32.lib
//    or  x86_64-w64-mingw32-g++ d3dold.cpp -ld3d11 -ld3d9 -ld3dcompiler_47
#define NOMINMAX
#define _CRT_SECURE_NO_WARNINGS
#include <windows.h>
#include <d3d11.h>
#include <d3d9.h>
#include <d3dcompiler.h>
#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

[[noreturn]] static void die(const std::string &m) {
    fprintf(stderr, "d3dold: %s\n", m.c_str());
    exit(1);
}
[[noreturn]] static void skip(const char *m) {
    printf("SKIP: %s\n", m);
    exit(77);
}
static void ok(HRESULT h, const char *what) {
    if (SUCCEEDED(h)) return;
    char b[200];
    snprintf(b, sizeof b, "%s: 0x%08lx", what, (unsigned long)h);
    die(b);
}
static std::vector<char> readAll(const std::string &p) {
    FILE *f = fopen(p.c_str(), "rb");
    if (!f) die("cannot read " + p);
    std::vector<char> d;
    char b[65536];
    for (size_t n; (n = fread(b, 1, sizeof b, f)) > 0;) d.insert(d.end(), b, b + n);
    fclose(f);
    return d;
}
static void writeAll(const std::string &p, const void *d, size_t n) {
    FILE *f = fopen(p.c_str(), "wb");
    if (!f || fwrite(d, 1, n, f) != n) die("cannot write " + p);
    fclose(f);
}
/// The parts of `s` between `by`, at most `most`: the last one keeps the rest (a path has a colon on Windows).
static std::vector<std::string> split(const std::string &s, char by, size_t most = 99) {
    std::vector<std::string> v;
    size_t at = 0;
    while (v.size() + 1 < most) {
        size_t e = s.find(by, at);
        if (e == std::string::npos) break;
        v.push_back(s.substr(at, e - at));
        at = e + 1;
    }
    v.push_back(s.substr(at));
    return v;
}
static ID3DBlob *compile(const std::string &file, const char *profile, const char *entry) {
    std::vector<char> src = readAll(file);
    ID3DBlob *code = nullptr, *log = nullptr;
    // FXC is strict for Direct3D 11; for Direct3D 9 that refuses sampler2D
    UINT flags = strstr(profile, "_3_0") ? 0 : D3DCOMPILE_ENABLE_STRICTNESS;
    HRESULT h = D3DCompile(src.data(), src.size(), "shader", nullptr, nullptr, entry, profile, flags, 0, &code, &log);
    if (FAILED(h)) die(std::string(profile) + " " + entry + ": " + (log ? (const char *)log->GetBufferPointer() : "D3DCompile failed"));
    return code;
}

struct Item {
    char letter;
    UINT reg;
    std::string how;
};
static std::vector<Item> items;
static std::vector<int> attrs; // floats of each vertex attribute
static std::vector<char> verts;
static UINT stride = 0, count = 3;

static void parse(int from, int argc, char **argv) {
    for (int i = from; i < argc; i++) {
        std::string a = argv[i];
        size_t e = a.find('=');
        if (e == std::string::npos) die("what is " + a);
        if (a.compare(0, e, "vertices") == 0) {
            auto p = split(a.substr(e + 1), ':', 2);
            for (auto &n : split(p[0], ',')) attrs.push_back(atoi(n.c_str())), stride += 4 * attrs.back();
            verts = readAll(p[1]);
            count = (UINT)verts.size() / stride;
        } else {
            items.push_back({a[0], (UINT)atoi(a.c_str() + 1), a.substr(e + 1)});
        }
    }
}
/// The bytes of mip level `l` of a texture of rgba32float with sides w and h.
static UINT64 levelBytes(UINT w, UINT h, UINT l) { return (UINT64)std::max(1u, w >> l) * std::max(1u, h >> l) * 16; }

static ID3D11Device *dev;
static ID3D11DeviceContext *cx;

static ID3D11Buffer *buffer(const void *d, size_t n, UINT bind, UINT misc) {
    D3D11_BUFFER_DESC b = {};
    b.ByteWidth = (UINT)((n + 15) & ~(size_t)15);
    b.BindFlags = bind;
    b.MiscFlags = misc;
    std::vector<char> full(b.ByteWidth);
    memcpy(full.data(), d, n);
    D3D11_SUBRESOURCE_DATA s = {full.data(), 0, 0};
    ID3D11Buffer *r = nullptr;
    ok(dev->CreateBuffer(&b, &s, &r), "CreateBuffer");
    return r;
}
/// The bytes of a buffer or of a 2D texture, rows without padding.
static std::vector<char> readBack(ID3D11Buffer *r) {
    D3D11_BUFFER_DESC d;
    r->GetDesc(&d);
    d.Usage = D3D11_USAGE_STAGING;
    d.BindFlags = d.MiscFlags = 0;
    d.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    ID3D11Buffer *b = nullptr;
    ok(dev->CreateBuffer(&d, nullptr, &b), "a staging buffer");
    cx->CopyResource(b, r);
    D3D11_MAPPED_SUBRESOURCE m;
    ok(cx->Map(b, 0, D3D11_MAP_READ, 0, &m), "Map");
    return std::vector<char>((char *)m.pData, (char *)m.pData + d.ByteWidth);
}

static int run11(int argc, char **argv) {
    const bool draw = !strcmp(argv[1], "render11");
    if (argc < (draw ? 9 : 7)) die("too few arguments");
    parse(draw ? 9 : 7, argc, argv);
    D3D_FEATURE_LEVEL want = D3D_FEATURE_LEVEL_11_0, got;
    HRESULT h = D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_WARP, nullptr, 0, &want, 1, D3D11_SDK_VERSION, &dev, &got, &cx);
    if (FAILED(h)) h = D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, &want, 1, D3D11_SDK_VERSION, &dev, &got, &cx);
    if (FAILED(h)) skip("no Direct3D 11 device of feature level 11.0");
    std::vector<std::pair<ID3D11Buffer *, std::string>> out;
    std::vector<size_t> sizes;
    for (auto &x : items) {
        if (x.letter == 's') {
            auto p = split(x.how, ':');
            D3D11_SAMPLER_DESC d = {};
            d.Filter = p[1] == "linear" ? D3D11_FILTER_MIN_MAG_MIP_LINEAR : D3D11_FILTER_MIN_MAG_MIP_POINT;
            d.AddressU = d.AddressV = d.AddressW = p.size() > 2 ? D3D11_TEXTURE_ADDRESS_WRAP : D3D11_TEXTURE_ADDRESS_CLAMP;
            d.MaxLOD = 1000;
            d.MaxAnisotropy = 1;
            d.ComparisonFunc = D3D11_COMPARISON_NEVER;
            ID3D11SamplerState *s = nullptr;
            ok(dev->CreateSamplerState(&d, &s), "CreateSamplerState");
            cx->CSSetSamplers(x.reg, 1, &s);
            cx->VSSetSamplers(x.reg, 1, &s);
            cx->PSSetSamplers(x.reg, 1, &s);
            continue;
        }
        ID3D11ShaderResourceView *srv = nullptr;
        const bool cube = x.how.compare(0, 5, "cube:") == 0;
        if (cube || x.how.compare(0, 4, "tex:") == 0) {
            auto p = split(x.how, ':', cube ? 4 : 5);
            UINT w = atoi(p[1].c_str()), hh = cube ? w : atoi(p[2].c_str()), levels = atoi(p[cube ? 2 : 3].c_str()), faces = cube ? 6 : 1;
            std::vector<char> data = readAll(p.back());
            D3D11_TEXTURE2D_DESC d = {};
            d.Width = w;
            d.Height = hh;
            d.MipLevels = levels;
            d.ArraySize = faces;
            d.Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
            d.SampleDesc.Count = 1;
            d.BindFlags = D3D11_BIND_SHADER_RESOURCE;
            d.MiscFlags = cube ? D3D11_RESOURCE_MISC_TEXTURECUBE : 0;
            std::vector<D3D11_SUBRESOURCE_DATA> s(levels * faces);
            const char *at = data.data();
            for (UINT l = 0; l < levels; l++)
                for (UINT f = 0; f < faces; f++) {
                    s[f * levels + l] = {at, std::max(1u, w >> l) * 16, 0};
                    at += levelBytes(w, hh, l);
                }
            if (at > data.data() + data.size()) die(p.back() + " is too short");
            ID3D11Texture2D *t = nullptr;
            ok(dev->CreateTexture2D(&d, s.data(), &t), "CreateTexture2D");
            ok(dev->CreateShaderResourceView(t, nullptr, &srv), "CreateShaderResourceView");
        } else {
            std::vector<char> data = readAll(x.how);
            if (x.letter == 'b') {
                ID3D11Buffer *b = buffer(data.data(), data.size(), D3D11_BIND_CONSTANT_BUFFER, 0);
                cx->CSSetConstantBuffers(x.reg, 1, &b);
                cx->VSSetConstantBuffers(x.reg, 1, &b);
                cx->PSSetConstantBuffers(x.reg, 1, &b);
                continue;
            }
            ID3D11Buffer *b = buffer(data.data(), data.size(), x.letter == 'u' ? D3D11_BIND_UNORDERED_ACCESS : D3D11_BIND_SHADER_RESOURCE, D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS);
            const UINT words = (UINT)(data.size() + 15) / 16 * 4;
            if (x.letter == 'u') {
                D3D11_UNORDERED_ACCESS_VIEW_DESC d = {};
                d.Format = DXGI_FORMAT_R32_TYPELESS;
                d.ViewDimension = D3D11_UAV_DIMENSION_BUFFER;
                d.Buffer.NumElements = words;
                d.Buffer.Flags = D3D11_BUFFER_UAV_FLAG_RAW;
                ID3D11UnorderedAccessView *u = nullptr;
                ok(dev->CreateUnorderedAccessView(b, &d, &u), "CreateUnorderedAccessView");
                cx->CSSetUnorderedAccessViews(x.reg, 1, &u, nullptr);
                out.push_back({b, x.how + ".out"});
                sizes.push_back(data.size());
                continue;
            }
            D3D11_SHADER_RESOURCE_VIEW_DESC d = {};
            d.Format = DXGI_FORMAT_R32_TYPELESS;
            d.ViewDimension = D3D11_SRV_DIMENSION_BUFFEREX;
            d.BufferEx.NumElements = words;
            d.BufferEx.Flags = D3D11_BUFFEREX_SRV_FLAG_RAW;
            ok(dev->CreateShaderResourceView(b, &d, &srv), "CreateShaderResourceView");
            // a buffer that the shader only reads has the content it had
            writeAll(x.how + ".out", data.data(), data.size());
        }
        cx->CSSetShaderResources(x.reg, 1, &srv);
        cx->VSSetShaderResources(x.reg, 1, &srv);
        cx->PSSetShaderResources(x.reg, 1, &srv);
    }
    if (!draw) {
        ID3DBlob *cs = compile(argv[2], "cs_5_0", argv[3]);
        ID3D11ComputeShader *s = nullptr;
        ok(dev->CreateComputeShader(cs->GetBufferPointer(), cs->GetBufferSize(), nullptr, &s), "CreateComputeShader");
        cx->CSSetShader(s, nullptr, 0);
        cx->Dispatch(atoi(argv[4]), atoi(argv[5]), atoi(argv[6]));
        for (size_t i = 0; i < out.size(); i++) writeAll(out[i].second, readBack(out[i].first).data(), sizes[i]);
        return 0;
    }
    const UINT W = atoi(argv[5]), H = atoi(argv[6]);
    ID3DBlob *vs = compile(argv[2], "vs_5_0", argv[3]), *ps = compile(argv[2], "ps_5_0", argv[4]);
    ID3D11VertexShader *v = nullptr;
    ID3D11PixelShader *p = nullptr;
    ok(dev->CreateVertexShader(vs->GetBufferPointer(), vs->GetBufferSize(), nullptr, &v), "CreateVertexShader");
    ok(dev->CreatePixelShader(ps->GetBufferPointer(), ps->GetBufferSize(), nullptr, &p), "CreatePixelShader");
    cx->VSSetShader(v, nullptr, 0);
    cx->PSSetShader(p, nullptr, 0);
    if (!attrs.empty()) {
        const DXGI_FORMAT f[] = {DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_R32G32B32_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT};
        std::vector<D3D11_INPUT_ELEMENT_DESC> e;
        UINT at = 0;
        for (size_t i = 0; i < attrs.size(); at += 4 * attrs[i++]) e.push_back({"TEXCOORD", (UINT)i, f[attrs[i] - 1], 0, at, D3D11_INPUT_PER_VERTEX_DATA, 0});
        ID3D11InputLayout *l = nullptr;
        ok(dev->CreateInputLayout(e.data(), (UINT)e.size(), vs->GetBufferPointer(), vs->GetBufferSize(), &l), "CreateInputLayout");
        cx->IASetInputLayout(l);
        ID3D11Buffer *b = buffer(verts.data(), verts.size(), D3D11_BIND_VERTEX_BUFFER, 0);
        UINT zero = 0;
        cx->IASetVertexBuffers(0, 1, &b, &stride, &zero);
    }
    auto paths = split(argv[7], ',');
    std::vector<ID3D11Texture2D *> t(paths.size());
    std::vector<ID3D11RenderTargetView *> rt(paths.size());
    D3D11_TEXTURE2D_DESC d = {};
    d.Width = W;
    d.Height = H;
    d.MipLevels = d.ArraySize = d.SampleDesc.Count = 1;
    d.Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
    d.BindFlags = D3D11_BIND_RENDER_TARGET;
    for (size_t i = 0; i < paths.size(); i++) {
        ok(dev->CreateTexture2D(&d, nullptr, &t[i]), "a render target");
        ok(dev->CreateRenderTargetView(t[i], nullptr, &rt[i]), "CreateRenderTargetView");
        const float zero[4] = {};
        cx->ClearRenderTargetView(rt[i], zero);
    }
    cx->OMSetRenderTargets((UINT)rt.size(), rt.data(), nullptr);
    D3D11_VIEWPORT vp = {0, 0, (float)W, (float)H, 0, 1};
    cx->RSSetViewports(1, &vp);
    D3D11_RASTERIZER_DESC rd = {};
    rd.FillMode = D3D11_FILL_SOLID;
    rd.CullMode = D3D11_CULL_NONE;
    rd.DepthClipEnable = TRUE;
    ID3D11RasterizerState *rs = nullptr;
    ok(dev->CreateRasterizerState(&rd, &rs), "CreateRasterizerState");
    cx->RSSetState(rs);
    cx->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    cx->DrawInstanced(count, atoi(argv[8]), 0, 0);
    d.Usage = D3D11_USAGE_STAGING;
    d.BindFlags = 0;
    d.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    for (size_t i = 0; i < paths.size(); i++) {
        ID3D11Texture2D *back = nullptr;
        ok(dev->CreateTexture2D(&d, nullptr, &back), "a staging texture");
        cx->CopyResource(back, t[i]);
        D3D11_MAPPED_SUBRESOURCE m;
        ok(cx->Map(back, 0, D3D11_MAP_READ, 0, &m), "Map of the target");
        std::vector<char> px;
        for (UINT y = 0; y < H; y++) px.insert(px.end(), (char *)m.pData + y * m.RowPitch, (char *)m.pData + y * m.RowPitch + W * 16);
        writeAll(paths[i], px.data(), px.size());
    }
    return 0;
}

static int run9(int argc, char **argv) {
    if (argc < 9) die("too few arguments");
    parse(9, argc, argv);
    const UINT W = atoi(argv[5]), H = atoi(argv[6]);
    ID3DBlob *vs = compile(argv[2], "vs_3_0", argv[3]), *ps = compile(argv[2], "ps_3_0", argv[4]);
    HWND win = CreateWindowA("STATIC", "d3dold", WS_OVERLAPPEDWINDOW, 0, 0, 64, 64, nullptr, nullptr, nullptr, nullptr);
    IDirect3D9 *d9 = Direct3DCreate9(D3D_SDK_VERSION);
    if (!d9 || !win) skip("no Direct3D 9");
    D3DCAPS9 caps;
    if (FAILED(d9->GetDeviceCaps(D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, &caps)) || caps.PixelShaderVersion < D3DPS_VERSION(3, 0)) skip("Direct3D 9 has no device with shader model 3.0");
    D3DPRESENT_PARAMETERS pp = {};
    pp.Windowed = TRUE;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.BackBufferFormat = D3DFMT_UNKNOWN;
    pp.hDeviceWindow = win;
    IDirect3DDevice9 *dv = nullptr;
    HRESULT h = d9->CreateDevice(D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, win, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dv);
    if (FAILED(h)) h = d9->CreateDevice(D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, win, D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp, &dv);
    if (FAILED(h)) skip("Direct3D 9 makes no device");
    IDirect3DVertexShader9 *v = nullptr;
    IDirect3DPixelShader9 *p = nullptr;
    ok(dv->CreateVertexShader((const DWORD *)vs->GetBufferPointer(), &v), "CreateVertexShader");
    ok(dv->CreatePixelShader((const DWORD *)ps->GetBufferPointer(), &p), "CreatePixelShader");
    dv->SetVertexShader(v);
    dv->SetPixelShader(p);
    // what puts the centers of the pixels where the other APIs have them (spec/shaders.md)
    const float half[4] = {-1.0f / W, 1.0f / H, 0, 0};
    ok(dv->SetVertexShaderConstantF(255, half, 1), "c255");
    for (auto &x : items) {
        if (x.letter == 'c') {
            std::vector<char> data = readAll(x.how);
            data.resize((data.size() + 15) / 16 * 16);
            ok(dv->SetVertexShaderConstantF(x.reg, (const float *)data.data(), (UINT)data.size() / 16), "SetVertexShaderConstantF");
            ok(dv->SetPixelShaderConstantF(x.reg, (const float *)data.data(), (UINT)data.size() / 16), "SetPixelShaderConstantF");
            continue;
        }
        if (x.how.compare(0, 4, "smp:") == 0) {
            auto q = split(x.how, ':');
            const DWORD f = q[1] == "linear" ? D3DTEXF_LINEAR : D3DTEXF_POINT, a = q.size() > 2 ? D3DTADDRESS_WRAP : D3DTADDRESS_CLAMP;
            for (auto s : {D3DSAMP_MINFILTER, D3DSAMP_MAGFILTER, D3DSAMP_MIPFILTER}) dv->SetSamplerState(x.reg, s, f);
            for (auto s : {D3DSAMP_ADDRESSU, D3DSAMP_ADDRESSV, D3DSAMP_ADDRESSW}) dv->SetSamplerState(x.reg, s, a);
            continue;
        }
        auto q = split(x.how, ':', 5);
        if (q[0] != "tex") die("Direct3D 9 runs with textures of 2 dimensions only");
        const UINT w = atoi(q[1].c_str()), hh = atoi(q[2].c_str()), levels = atoi(q[3].c_str());
        std::vector<char> data = readAll(q[4]);
        IDirect3DTexture9 *t = nullptr;
        if (FAILED(dv->CreateTexture(w, hh, levels, 0, D3DFMT_A32B32G32R32F, D3DPOOL_MANAGED, &t, nullptr))) skip("Direct3D 9 has no textures of floats");
        const char *at = data.data();
        for (UINT l = 0; l < levels; l++) {
            const UINT row = std::max(1u, w >> l) * 16;
            D3DLOCKED_RECT r;
            ok(t->LockRect(l, &r, nullptr, 0), "LockRect");
            for (UINT y = 0; y < std::max(1u, hh >> l); y++, at += row) memcpy((char *)r.pBits + y * r.Pitch, at, row);
            t->UnlockRect(l);
        }
        ok(dv->SetTexture(x.reg, t), "SetTexture");
    }
    if (attrs.empty()) die("Direct3D 9 draws vertices");
    std::vector<D3DVERTEXELEMENT9> e;
    UINT at = 0;
    for (size_t i = 0; i < attrs.size(); at += 4 * attrs[i++]) e.push_back({0, (WORD)at, (BYTE)(D3DDECLTYPE_FLOAT1 + attrs[i] - 1), D3DDECLMETHOD_DEFAULT, D3DDECLUSAGE_TEXCOORD, (BYTE)i});
    e.push_back(D3DDECL_END());
    IDirect3DVertexDeclaration9 *decl = nullptr;
    ok(dv->CreateVertexDeclaration(e.data(), &decl), "CreateVertexDeclaration");
    dv->SetVertexDeclaration(decl);
    IDirect3DSurface9 *target = nullptr, *back = nullptr;
    if (FAILED(dv->CreateRenderTarget(W, H, D3DFMT_A32B32G32R32F, D3DMULTISAMPLE_NONE, 0, FALSE, &target, nullptr))) skip("Direct3D 9 has no render targets of floats");
    ok(dv->CreateOffscreenPlainSurface(W, H, D3DFMT_A32B32G32R32F, D3DPOOL_SYSTEMMEM, &back, nullptr), "CreateOffscreenPlainSurface");
    ok(dv->SetRenderTarget(0, target), "SetRenderTarget");
    dv->SetRenderState(D3DRS_CULLMODE, D3DCULL_NONE);
    dv->SetRenderState(D3DRS_ZENABLE, D3DZB_FALSE);
    dv->Clear(0, nullptr, D3DCLEAR_TARGET, 0, 1, 0);
    ok(dv->BeginScene(), "BeginScene");
    ok(dv->DrawPrimitiveUP(D3DPT_TRIANGLELIST, count / 3, verts.data(), stride), "DrawPrimitiveUP");
    dv->EndScene();
    ok(dv->GetRenderTargetData(target, back), "GetRenderTargetData");
    D3DLOCKED_RECT r;
    ok(back->LockRect(&r, nullptr, D3DLOCK_READONLY), "LockRect of the target");
    std::vector<char> px;
    for (UINT y = 0; y < H; y++) px.insert(px.end(), (char *)r.pBits + y * r.Pitch, (char *)r.pBits + y * r.Pitch + W * 16);
    writeAll(argv[7], px.data(), px.size());
    return 0;
}

int main(int argc, char **argv) {
    std::string how = argc > 1 ? argv[1] : "";
    if (how == "compile" && argc == 5) return compile(argv[2], argv[3], argv[4]), 0;
    if (how == "compute" || how == "render11") return run11(argc, argv);
    if (how == "render9") return run9(argc, argv);
    die("usage: d3dold compile|compute|render11|render9 ...");
}
