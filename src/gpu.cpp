// SDK types keep the WDDM driver ABI out of the Rust UI.
#include <windows.h>
#include <dxgi.h>
#include <d3dkmthk.h>

extern "C" bool meter_gpu(LUID *id, UINT64 *capacity, WCHAR *name) {
    IDXGIFactory1 *factory = nullptr;
    if (FAILED(CreateDXGIFactory1(__uuidof(IDXGIFactory1), (void**)&factory))) return false;
    *capacity = 0;
    for (UINT i = 0; ; ++i) {
        IDXGIAdapter1 *adapter = nullptr;
        if (factory->EnumAdapters1(i, &adapter) != S_OK) break;
        DXGI_ADAPTER_DESC1 desc{};
        HRESULT result = adapter->GetDesc1(&desc);
        adapter->Release();
        if (SUCCEEDED(result) && !(desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE)
            && desc.DedicatedVideoMemory > *capacity) {
            *id = desc.AdapterLuid;
            *capacity = desc.DedicatedVideoMemory;
            memcpy(name, desc.Description, sizeof(desc.Description));
        }
    }
    factory->Release();
    return *capacity != 0;
}

extern "C" bool meter_resident(LUID id, UINT64 *used) {
    D3DKMT_QUERYSTATISTICS query{};
    query.AdapterLuid = id;
    query.Type = D3DKMT_QUERYSTATISTICS_ADAPTER;
    if (D3DKMTQueryStatistics(&query) < 0) return false;
    const ULONG count = query.QueryResult.AdapterInformation.NbSegments;
    *used = 0;
    bool found = false;
    for (ULONG i = 0; i < count; ++i) {
        D3DKMT_QUERYSTATISTICS segment{};
        segment.AdapterLuid = id;
        segment.Type = D3DKMT_QUERYSTATISTICS_SEGMENT;
        segment.QuerySegment.SegmentId = i;
        if (D3DKMTQueryStatistics(&segment) < 0) return false;
        const auto &info = segment.QueryResult.SegmentInformation;
        if (!info.Aperture) {
            found = true;
            *used += info.BytesResident;
        }
    }
    return found;
}
