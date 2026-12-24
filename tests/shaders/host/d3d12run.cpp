// A tiny Direct3D 12 host for tests/shaders/dxc.sh: runs DXIL on the WARP adapter (software, on every Windows).
//
//   d3d12run compute CS.dxil GX GY GZ  RES...                dispatch GX*GY*GZ workgroups
//   d3d12run mesh MS.dxil PS.dxil W H OUT GX GY GZ  RES...   draw into a W x H rgba32float target, write OUT
//   d3d12run render VS.dxil PS.dxil W H OUT N  RES...        the same with N instances of 3 vertices (no vertex buffer)
//   RES: cbv@N:PATH | srv@N:PATH (a raw buffer) | uav@N:PATH (written back to PATH.out)
//        tabletex@N:W:H:L:PATH (register tN of space1, where the tables of textures are): rgba32float, L mip levels
//                              one after the other, each half the size
//        smp@N:linear|nearest[:repeat]  the sampler of binding N: naga's HLSL takes it from a heap of samplers
//                              (s0 of space0) at the place nagaGroup0SamplerIndexArray (t0 of space255) gives
//        accel@N:PATH (register tN): one instance, identity, mask 0xff, id 0, of the opaque triangles of PATH
//                                    (9 floats per triangle), as metalrun.m has it
// Exit code 77 and a line SKIP when WARP lacks what the run needs (f16, ray queries, mesh shaders).
// Build: cl /std:c++17 /EHsc d3d12run.cpp d3d12.lib dxgi.lib
#define NOMINMAX
#define _CRT_SECURE_NO_WARNINGS
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_4.h>
#include <wrl/client.h>
#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>
using Microsoft::WRL::ComPtr;
typedef ComPtr<ID3D12Resource> Res;

static ComPtr<ID3D12Device5> dev;

static void ok(HRESULT h, const char *what) {
    if (SUCCEEDED(h)) return;
    fprintf(stderr, "d3d12run: %s: 0x%08lx\n", what, (unsigned long)h);
    if (dev && h == DXGI_ERROR_DEVICE_REMOVED) fprintf(stderr, "removed: 0x%08lx\n", (unsigned long)dev->GetDeviceRemovedReason());
    exit(1);
}
static std::vector<char> readAll(const std::string &p) {
    FILE *f = fopen(p.c_str(), "rb");
    if (!f) { fprintf(stderr, "d3d12run: cannot read %s\n", p.c_str()); exit(2); }
    std::vector<char> d;
    char b[65536];
    for (size_t n; (n = fread(b, 1, sizeof b, f)) > 0;) d.insert(d.end(), b, b + n);
    fclose(f);
    return d;
}
static void writeAll(const std::string &p, const void *d, size_t n) {
    FILE *f = fopen(p.c_str(), "wb");
    if (!f || fwrite(d, 1, n, f) != n) { fprintf(stderr, "d3d12run: cannot write %s\n", p.c_str()); exit(2); }
    fclose(f);
}
static Res buffer(UINT64 size, D3D12_HEAP_TYPE heap, D3D12_RESOURCE_STATES state, bool uav) {
    D3D12_HEAP_PROPERTIES hp = {};
    hp.Type = heap;
    D3D12_RESOURCE_DESC d = {};
    d.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
    d.Width = (size + 255) & ~255ull;
    d.Height = d.DepthOrArraySize = d.MipLevels = 1;
    d.SampleDesc.Count = 1;
    d.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
    d.Flags = uav ? D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS : D3D12_RESOURCE_FLAG_NONE;
    Res r;
    ok(dev->CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &d, state, nullptr, IID_PPV_ARGS(&r)), "a buffer");
    return r;
}
static Res upload(const void *d, size_t n) {
    Res r = buffer(n ? n : 4, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ, false);
    void *p;
    ok(r->Map(0, nullptr, &p), "Map");
    memcpy(p, d, n);
    r->Unmap(0, nullptr);
    return r;
}
static D3D12_RESOURCE_BARRIER trans(ID3D12Resource *r, D3D12_RESOURCE_STATES a, D3D12_RESOURCE_STATES b) {
    D3D12_RESOURCE_BARRIER x = {};
    x.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
    x.Transition.pResource = r;
    x.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
    x.Transition.StateBefore = a;
    x.Transition.StateAfter = b;
    return x;
}
// a subobject of a pipeline state stream
template <typename T, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE K> struct alignas(void *) Sub {
    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE type = K;
    T v = {};
};
struct Bound {
    std::string path;
    Res r, back;
    size_t size;
};

int main(int argc, char **argv) {
    if (argc < 6) { fprintf(stderr, "usage: see d3d12run.cpp\n"); return 2; }
    bool mesh = !strcmp(argv[1], "mesh"), render = !strcmp(argv[1], "render");
    if ((mesh && argc < 10) || (render && argc < 8)) { fprintf(stderr, "usage: see d3d12run.cpp\n"); return 2; }
    ComPtr<IDXGIFactory4> fac;
    ComPtr<IDXGIAdapter> warp;
    ok(CreateDXGIFactory1(IID_PPV_ARGS(&fac)), "CreateDXGIFactory1");
    ok(fac->EnumWarpAdapter(IID_PPV_ARGS(&warp)), "EnumWarpAdapter");
    ok(D3D12CreateDevice(warp.Get(), D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&dev)), "D3D12CreateDevice");

    D3D12_FEATURE_DATA_SHADER_MODEL sm = {D3D_SHADER_MODEL_6_5};
    D3D12_FEATURE_DATA_D3D12_OPTIONS4 o4 = {};
    D3D12_FEATURE_DATA_D3D12_OPTIONS5 o5 = {};
    D3D12_FEATURE_DATA_D3D12_OPTIONS7 o7 = {};
    if (FAILED(dev->CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, &sm, sizeof sm))) sm.HighestShaderModel = D3D_SHADER_MODEL_5_1;
    dev->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS4, &o4, sizeof o4);
    dev->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5, &o5, sizeof o5);
    dev->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS7, &o7, sizeof o7);
    printf("WARP: shader model %x.%x, f16 %d, ray tracing tier %d, mesh shader tier %d\n", sm.HighestShaderModel >> 4, sm.HighestShaderModel & 15,
           o4.Native16BitShaderOpsSupported, o5.RaytracingTier, o7.MeshShaderTier);
    bool accel = false;
    for (int i = 2; i < argc; i++) accel |= !strncmp(argv[i], "accel@", 6);
    const char *lacks = sm.HighestShaderModel < D3D_SHADER_MODEL_6_5 ? "shader model 6.5" : !o4.Native16BitShaderOpsSupported ? "16-bit types"
        : accel && o5.RaytracingTier < D3D12_RAYTRACING_TIER_1_1 ? "ray queries" : mesh && o7.MeshShaderTier < D3D12_MESH_SHADER_TIER_1 ? "mesh shaders" : nullptr;
    if (lacks) { printf("SKIP: this WARP has no %s\n", lacks); return 77; }

    ComPtr<ID3D12CommandQueue> q;
    ComPtr<ID3D12CommandAllocator> al;
    ComPtr<ID3D12GraphicsCommandList6> cl;
    D3D12_COMMAND_QUEUE_DESC qd = {};
    ok(dev->CreateCommandQueue(&qd, IID_PPV_ARGS(&q)), "CreateCommandQueue");
    ok(dev->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&al)), "CreateCommandAllocator");
    ok(dev->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, al.Get(), nullptr, IID_PPV_ARGS(&cl)), "CreateCommandList");

    // resources: each a root descriptor
    std::vector<Res> keep;
    std::vector<Bound> outs;
    std::vector<D3D12_ROOT_PARAMETER> params;
    std::vector<D3D12_GPU_VIRTUAL_ADDRESS> at;
    // tables of textures (one SRV range of space1) and samplers (naga's heap): descriptor tables
    struct Tex { unsigned reg, w, h, levels; std::string path; };
    struct Smp { unsigned at; std::string how; };
    std::vector<Tex> texs;
    std::vector<Smp> smps;
    for (int i = mesh ? 10 : render ? 8 : 6; i < argc; i++) {
        char kind[16], path[4096];
        unsigned reg;
        if (sscanf(argv[i], "%15[a-z]@%u:%4095[^\n]", kind, &reg, path) != 3) { fprintf(stderr, "d3d12run: bad %s\n", argv[i]); return 2; }
        if (!strcmp(kind, "smp")) { smps.push_back({reg, path}); continue; }
        if (!strcmp(kind, "tabletex")) {
            Tex t = {reg};
            char file[4096];
            if (sscanf(path, "%u:%u:%u:%4095[^\n]", &t.w, &t.h, &t.levels, file) != 4) { fprintf(stderr, "d3d12run: bad %s\n", argv[i]); return 2; }
            t.path = file;
            texs.push_back(t);
            continue;
        }
        std::vector<char> d = readAll(path);
        D3D12_ROOT_PARAMETER p = {};
        p.ShaderVisibility = D3D12_SHADER_VISIBILITY_ALL;
        p.Descriptor.ShaderRegister = reg;
        p.ParameterType = !strcmp(kind, "cbv") ? D3D12_ROOT_PARAMETER_TYPE_CBV : !strcmp(kind, "uav") ? D3D12_ROOT_PARAMETER_TYPE_UAV : D3D12_ROOT_PARAMETER_TYPE_SRV;
        Res r = upload(d.data(), d.size());
        keep.push_back(r);
        if (!strcmp(kind, "uav")) {
            Bound b = {path, buffer(d.size(), D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON, true), buffer(d.size(), D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, false), d.size()};
            cl->CopyBufferRegion(b.r.Get(), 0, r.Get(), 0, d.size());
            D3D12_RESOURCE_BARRIER t = trans(b.r.Get(), D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            cl->ResourceBarrier(1, &t);
            at.push_back(b.r->GetGPUVirtualAddress());
            outs.push_back(b);
        } else if (!strcmp(kind, "accel")) {
            D3D12_RAYTRACING_GEOMETRY_DESC g = {};
            g.Type = D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES;
            g.Flags = D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE;
            g.Triangles.VertexFormat = DXGI_FORMAT_R32G32B32_FLOAT;
            g.Triangles.VertexCount = (UINT)(d.size() / 12);
            g.Triangles.VertexBuffer = {r->GetGPUVirtualAddress(), 12};
            D3D12_GPU_VIRTUAL_ADDRESS below = 0;
            for (int top = 0; top < 2; top++) {
                D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC b = {};
                b.Inputs.Type = top ? D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL : D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL;
                b.Inputs.DescsLayout = D3D12_ELEMENTS_LAYOUT_ARRAY;
                b.Inputs.NumDescs = 1;
                if (top) {
                    D3D12_RAYTRACING_INSTANCE_DESC in = {};
                    for (int k = 0; k < 3; k++) in.Transform[k][k] = 1;
                    in.InstanceMask = 0xff;
                    in.AccelerationStructure = below;
                    keep.push_back(upload(&in, sizeof in));
                    b.Inputs.InstanceDescs = keep.back()->GetGPUVirtualAddress();
                } else {
                    b.Inputs.pGeometryDescs = &g;
                }
                D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO pi = {};
                dev->GetRaytracingAccelerationStructurePrebuildInfo(&b.Inputs, &pi);
                Res scratch = buffer(pi.ScratchDataSizeInBytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON, true);
                Res as = buffer(pi.ResultDataMaxSizeInBytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE, true);
                b.ScratchAccelerationStructureData = scratch->GetGPUVirtualAddress();
                b.DestAccelerationStructureData = below = as->GetGPUVirtualAddress();
                cl->BuildRaytracingAccelerationStructure(&b, 0, nullptr);
                D3D12_RESOURCE_BARRIER u = {};
                u.Type = D3D12_RESOURCE_BARRIER_TYPE_UAV;
                u.UAV.pResource = as.Get();
                cl->ResourceBarrier(1, &u);
                keep.push_back(scratch);
                keep.push_back(as);
            }
            at.push_back(below);
        } else {
            at.push_back(r->GetGPUVirtualAddress());
        }
        params.push_back(p);
    }
    ComPtr<ID3D12DescriptorHeap> srvHeap, smpHeap;
    std::vector<ID3D12DescriptorHeap *> heaps;
    std::vector<std::pair<UINT, D3D12_GPU_DESCRIPTOR_HANDLE>> tables; // root parameter, its descriptors
    D3D12_DESCRIPTOR_RANGE ranges[3] = {};
    if (!texs.empty()) {
        UINT n = 0;
        for (Tex &t : texs) n = std::max(n, t.reg + 1);
        D3D12_DESCRIPTOR_HEAP_DESC hd = {D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, n, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, 0};
        ok(dev->CreateDescriptorHeap(&hd, IID_PPV_ARGS(&srvHeap)), "CreateDescriptorHeap (textures)");
        UINT step = dev->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        for (Tex &t : texs) {
            D3D12_HEAP_PROPERTIES hp = {};
            hp.Type = D3D12_HEAP_TYPE_DEFAULT;
            D3D12_RESOURCE_DESC td = {};
            td.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
            td.Width = t.w;
            td.Height = t.h;
            td.DepthOrArraySize = 1;
            td.MipLevels = (UINT16)t.levels;
            td.Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
            td.SampleDesc.Count = 1;
            Res r;
            ok(dev->CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &td, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&r)), "a texture");
            std::vector<D3D12_PLACED_SUBRESOURCE_FOOTPRINT> fp(t.levels);
            UINT64 total = 0;
            dev->GetCopyableFootprints(&td, 0, t.levels, 0, fp.data(), nullptr, nullptr, &total);
            std::vector<char> d = readAll(t.path), up((size_t)total);
            size_t from = 0;
            for (UINT l = 0; l < t.levels; l++) {
                UINT w = std::max(1u, t.w >> l), h = std::max(1u, t.h >> l);
                if (from + (size_t)w * h * 16 > d.size()) { fprintf(stderr, "d3d12run: %s is too short for %u levels\n", t.path.c_str(), t.levels); return 2; }
                for (UINT y = 0; y < h; y++) memcpy(&up[fp[l].Offset + (size_t)y * fp[l].Footprint.RowPitch], &d[from + (size_t)y * w * 16], (size_t)w * 16);
                from += (size_t)w * h * 16;
            }
            Res u = upload(up.data(), up.size());
            for (UINT l = 0; l < t.levels; l++) {
                D3D12_TEXTURE_COPY_LOCATION to = {}, src = {};
                to.pResource = r.Get();
                to.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
                to.SubresourceIndex = l;
                src.pResource = u.Get();
                src.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
                src.PlacedFootprint = fp[l];
                cl->CopyTextureRegion(&to, 0, 0, 0, &src, nullptr);
            }
            D3D12_RESOURCE_BARRIER b = trans(r.Get(), D3D12_RESOURCE_STATE_COPY_DEST,
                                             D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
            cl->ResourceBarrier(1, &b);
            D3D12_SHADER_RESOURCE_VIEW_DESC sv = {};
            sv.Format = td.Format;
            sv.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
            sv.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
            sv.Texture2D.MipLevels = t.levels;
            D3D12_CPU_DESCRIPTOR_HANDLE h = srvHeap->GetCPUDescriptorHandleForHeapStart();
            h.ptr += (SIZE_T)t.reg * step;
            dev->CreateShaderResourceView(r.Get(), &sv, h);
            keep.push_back(r);
            keep.push_back(u);
        }
        ranges[0] = {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, n, 0, 1, 0};
        D3D12_ROOT_PARAMETER p = {};
        p.ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        p.ShaderVisibility = D3D12_SHADER_VISIBILITY_ALL;
        p.DescriptorTable = {1, &ranges[0]};
        tables.push_back({(UINT)params.size(), srvHeap->GetGPUDescriptorHandleForHeapStart()});
        params.push_back(p);
        at.push_back(0);
        heaps.push_back(srvHeap.Get());
    }
    if (!smps.empty()) {
        // naga declares 2048 samplers and 2048 comparison samplers (s0 of space1): both tables start at the same heap
        D3D12_DESCRIPTOR_HEAP_DESC hd = {D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 2048, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, 0};
        ok(dev->CreateDescriptorHeap(&hd, IID_PPV_ARGS(&smpHeap)), "CreateDescriptorHeap (samplers)");
        UINT step = dev->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER);
        std::vector<UINT> index;
        for (Smp &m : smps) {
            bool lin = m.how.rfind("linear", 0) == 0, repeat = m.how.find(":repeat") != std::string::npos;
            D3D12_SAMPLER_DESC sd = {};
            sd.Filter = lin ? D3D12_FILTER_MIN_MAG_MIP_LINEAR : D3D12_FILTER_MIN_MAG_MIP_POINT;
            sd.AddressU = sd.AddressV = sd.AddressW = repeat ? D3D12_TEXTURE_ADDRESS_MODE_WRAP : D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
            sd.MaxLOD = D3D12_FLOAT32_MAX;
            sd.ComparisonFunc = D3D12_COMPARISON_FUNC_NEVER;
            D3D12_CPU_DESCRIPTOR_HANDLE h = smpHeap->GetCPUDescriptorHandleForHeapStart();
            h.ptr += (SIZE_T)m.at * step;
            dev->CreateSampler(&sd, h);
            if (index.size() <= m.at) index.resize(m.at + 1);
            index[m.at] = m.at;
        }
        for (UINT space = 0; space < 2; space++) {
            ranges[1 + space] = {D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER, 2048, 0, space, 0};
            D3D12_ROOT_PARAMETER p = {};
            p.ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
            p.ShaderVisibility = D3D12_SHADER_VISIBILITY_ALL;
            p.DescriptorTable = {1, &ranges[1 + space]};
            tables.push_back({(UINT)params.size(), smpHeap->GetGPUDescriptorHandleForHeapStart()});
            params.push_back(p);
            at.push_back(0);
        }
        Res r = upload(index.data(), index.size() * 4);
        keep.push_back(r);
        D3D12_ROOT_PARAMETER p = {};
        p.ParameterType = D3D12_ROOT_PARAMETER_TYPE_SRV;
        p.ShaderVisibility = D3D12_SHADER_VISIBILITY_ALL;
        p.Descriptor = {0, 255};
        params.push_back(p);
        at.push_back(r->GetGPUVirtualAddress());
        heaps.push_back(smpHeap.Get());
    }
    auto table = [&](UINT k) {
        for (auto &t : tables) if (t.first == k) return t.second;
        return D3D12_GPU_DESCRIPTOR_HANDLE{0};
    };
    D3D12_ROOT_SIGNATURE_DESC rd = {};
    rd.NumParameters = (UINT)params.size();
    rd.pParameters = params.data();
    ComPtr<ID3DBlob> blob, err;
    ok(D3D12SerializeRootSignature(&rd, D3D_ROOT_SIGNATURE_VERSION_1, &blob, &err), "D3D12SerializeRootSignature");
    ComPtr<ID3D12RootSignature> root;
    ok(dev->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(), IID_PPV_ARGS(&root)), "CreateRootSignature");

    std::vector<char> code = readAll(argv[2]), ps;
    ComPtr<ID3D12PipelineState> pso;
    Res target, back;
    ComPtr<ID3D12DescriptorHeap> heap;
    UINT W = 0, H = 0, pitch = 0;
    if (!mesh && !render) {
        D3D12_COMPUTE_PIPELINE_STATE_DESC pd = {};
        pd.pRootSignature = root.Get();
        pd.CS = {code.data(), code.size()};
        ok(dev->CreateComputePipelineState(&pd, IID_PPV_ARGS(&pso)), "CreateComputePipelineState");
        cl->SetPipelineState(pso.Get());
        if (!heaps.empty()) cl->SetDescriptorHeaps((UINT)heaps.size(), heaps.data());
        cl->SetComputeRootSignature(root.Get());
        for (UINT k = 0; k < params.size(); k++) {
            if (params[k].ParameterType == D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE) cl->SetComputeRootDescriptorTable(k, table(k));
            else if (params[k].ParameterType == D3D12_ROOT_PARAMETER_TYPE_CBV) cl->SetComputeRootConstantBufferView(k, at[k]);
            else if (params[k].ParameterType == D3D12_ROOT_PARAMETER_TYPE_UAV) cl->SetComputeRootUnorderedAccessView(k, at[k]);
            else cl->SetComputeRootShaderResourceView(k, at[k]);
        }
        cl->Dispatch(atoi(argv[3]), atoi(argv[4]), atoi(argv[5]));
    } else {
        ps = readAll(argv[3]);
        W = atoi(argv[4]);
        H = atoi(argv[5]);
        pitch = (W * 16 + 255) & ~255u;
        struct {
            Sub<ID3D12RootSignature *, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE> root;
            Sub<D3D12_SHADER_BYTECODE, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS> ms;
            Sub<D3D12_SHADER_BYTECODE, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS> ps;
            Sub<D3D12_BLEND_DESC, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND> blend;
            Sub<UINT, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK> mask;
            Sub<D3D12_RASTERIZER_DESC, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER> raster;
            Sub<D3D12_DEPTH_STENCIL_DESC, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL> depth;
            Sub<D3D12_RT_FORMAT_ARRAY, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS> rt;
            Sub<DXGI_SAMPLE_DESC, D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC> sample;
        } s;
        s.root.v = root.Get();
        s.ms.v = {code.data(), code.size()};
        s.ps.v = {ps.data(), ps.size()};
        for (auto &b : s.blend.v.RenderTarget) b.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
        s.mask.v = ~0u;
        s.raster.v.FillMode = D3D12_FILL_MODE_SOLID;
        s.raster.v.CullMode = D3D12_CULL_MODE_NONE;
        s.raster.v.DepthClipEnable = TRUE;
        s.rt.v.NumRenderTargets = 1;
        s.rt.v.RTFormats[0] = DXGI_FORMAT_R32G32B32A32_FLOAT;
        s.sample.v.Count = 1;
        if (render) {
            D3D12_GRAPHICS_PIPELINE_STATE_DESC gd = {};
            gd.pRootSignature = root.Get();
            gd.VS = {code.data(), code.size()};
            gd.PS = s.ps.v;
            gd.BlendState = s.blend.v;
            gd.SampleMask = ~0u;
            gd.RasterizerState = s.raster.v;
            gd.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
            gd.NumRenderTargets = 1;
            gd.RTVFormats[0] = DXGI_FORMAT_R32G32B32A32_FLOAT;
            gd.SampleDesc.Count = 1;
            ok(dev->CreateGraphicsPipelineState(&gd, IID_PPV_ARGS(&pso)), "CreateGraphicsPipelineState");
        } else {
            D3D12_PIPELINE_STATE_STREAM_DESC sd = {sizeof s, &s};
            ok(dev->CreatePipelineState(&sd, IID_PPV_ARGS(&pso)), "CreatePipelineState (mesh)");
        }

        D3D12_HEAP_PROPERTIES hp = {};
        hp.Type = D3D12_HEAP_TYPE_DEFAULT;
        D3D12_RESOURCE_DESC td = {};
        td.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
        td.Width = W;
        td.Height = H;
        td.DepthOrArraySize = td.MipLevels = 1;
        td.Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        td.SampleDesc.Count = 1;
        td.Flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        D3D12_CLEAR_VALUE cv = {};
        cv.Format = td.Format;
        ok(dev->CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &td, D3D12_RESOURCE_STATE_RENDER_TARGET, &cv, IID_PPV_ARGS(&target)), "the target");
        back = buffer((UINT64)pitch * H, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, false);
        D3D12_DESCRIPTOR_HEAP_DESC hd = {D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1, D3D12_DESCRIPTOR_HEAP_FLAG_NONE, 0};
        ok(dev->CreateDescriptorHeap(&hd, IID_PPV_ARGS(&heap)), "CreateDescriptorHeap");
        D3D12_CPU_DESCRIPTOR_HANDLE rtv = heap->GetCPUDescriptorHandleForHeapStart();
        dev->CreateRenderTargetView(target.Get(), nullptr, rtv);
        cl->SetPipelineState(pso.Get());
        if (!heaps.empty()) cl->SetDescriptorHeaps((UINT)heaps.size(), heaps.data());
        cl->SetGraphicsRootSignature(root.Get());
        for (UINT k = 0; k < params.size(); k++) {
            if (params[k].ParameterType == D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE) cl->SetGraphicsRootDescriptorTable(k, table(k));
            else if (params[k].ParameterType == D3D12_ROOT_PARAMETER_TYPE_CBV) cl->SetGraphicsRootConstantBufferView(k, at[k]);
            else if (params[k].ParameterType == D3D12_ROOT_PARAMETER_TYPE_UAV) cl->SetGraphicsRootUnorderedAccessView(k, at[k]);
            else cl->SetGraphicsRootShaderResourceView(k, at[k]);
        }
        D3D12_VIEWPORT vp = {0, 0, (float)W, (float)H, 0, 1};
        D3D12_RECT sc = {0, 0, (LONG)W, (LONG)H};
        float zero[4] = {};
        cl->RSSetViewports(1, &vp);
        cl->RSSetScissorRects(1, &sc);
        cl->OMSetRenderTargets(1, &rtv, FALSE, nullptr);
        cl->ClearRenderTargetView(rtv, zero, 0, nullptr);
        if (render) {
            cl->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            cl->DrawInstanced(3, atoi(argv[7]), 0, 0);
        } else {
            cl->DispatchMesh(atoi(argv[7]), atoi(argv[8]), atoi(argv[9]));
        }
        D3D12_RESOURCE_BARRIER t = trans(target.Get(), D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE);
        cl->ResourceBarrier(1, &t);
        D3D12_TEXTURE_COPY_LOCATION to = {}, from = {};
        to.pResource = back.Get();
        to.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        to.PlacedFootprint.Footprint = {td.Format, W, H, 1, pitch};
        from.pResource = target.Get();
        from.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
        cl->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    }
    for (Bound &b : outs) {
        D3D12_RESOURCE_BARRIER t = trans(b.r.Get(), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
        cl->ResourceBarrier(1, &t);
        cl->CopyBufferRegion(b.back.Get(), 0, b.r.Get(), 0, b.size);
    }
    ok(cl->Close(), "Close");
    ID3D12CommandList *lists[] = {cl.Get()};
    q->ExecuteCommandLists(1, lists);
    ComPtr<ID3D12Fence> fence;
    ok(dev->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence)), "CreateFence");
    ok(q->Signal(fence.Get(), 1), "Signal");
    ok(fence->SetEventOnCompletion(1, nullptr), "the fence"); // without an event it waits
    ok(dev->GetDeviceRemovedReason(), "the run");
    for (Bound &b : outs) {
        void *p;
        ok(b.back->Map(0, nullptr, &p), "Map");
        writeAll(b.path + ".out", p, b.size);
    }
    if (mesh || render) {
        char *p;
        ok(back->Map(0, nullptr, (void **)&p), "Map");
        std::vector<char> t((size_t)W * H * 16);
        for (UINT y = 0; y < H; y++) memcpy(&t[(size_t)y * W * 16], p + (size_t)y * pitch, W * 16);
        writeAll(argv[6], t.data(), t.size());
    }
    return 0;
}
