#!/bin/bash
# Writes d3d.fdg and d3d.c, the bindings of triangle.fdg, from Windows.Win32.winmd.
# The metadata: tools/winmd.sh downloads it once (Microsoft's crate windows-bindgen, MIT or Apache-2.0) and prints its path.
set -e
cd "$(dirname "$0")"
FLEDGE=${FLEDGE:-../../target/release/fledge}
WINMD=${WINMD:-$(bash ../../tools/winmd.sh)}
"$FLEDGE" bind d3d.fdg --winmd "$WINMD" \
	CreateDXGIFactory2 IDXGIFactory4 IDXGIAdapter D3D12CreateDevice D3D12SerializeRootSignature D3DCompile \
	ID3D12Device ID3D12CommandQueue ID3D12CommandAllocator ID3D12GraphicsCommandList ID3D12Fence ID3D12Resource \
	ID3D12DescriptorHeap ID3D12RootSignature ID3D12PipelineState ID3DBlob \
	D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES D3DCOMPILE_OPTIMIZATION_LEVEL3 D3D12_COLOR_WRITE_ENABLE
