// The downsweep of a reduce-then-scan prefix sum (Thomas Smith, GPUPrefixSums, rts.wgsl; MIT): each workgroup of
// 256 scans 1024 uint4s with wave scans, a scan of the wave totals in shared memory, and the inclusive sums of the
// blocks before it (the reduction that the reduce and spine passes leave).
struct Info {
    uint size;
    uint vec_size;
    uint thread_blocks;
    uint _pad;
};

ConstantBuffer<Info> info;
StructuredBuffer<uint4> scan_in;
RWStructuredBuffer<uint4> scan_out;
StructuredBuffer<uint> reduction;

static const uint BLOCK_DIM = 256;
static const uint VEC4_SPT = 4;
static const uint VEC_PART_SIZE = 1024;
groupshared uint wg_reduce[64];

uint inclusive_add(uint v) {
    return WavePrefixSum(v) + v;
}

[shader("compute")]
[numthreads(BLOCK_DIM, 1, 1)]
void scan(uint3 tid: SV_GroupThreadID, uint3 wgid: SV_GroupID) {
    let laneid = WaveGetLaneIndex();
    let lane_count = WaveGetLaneCount();
    let threadid = tid.x;
    let sid = threadid / lane_count;
    let block = wgid.x;
    let last = info.thread_blocks - 1;
    let s_offset = laneid + sid * lane_count * VEC4_SPT;
    let dev_offset = block * VEC_PART_SIZE;

    // each invocation scans its 4 uint4s within the wave
    uint4 t_scan[VEC4_SPT];
    var i = s_offset + dev_offset;
    for (uint k = 0; k < VEC4_SPT; k++) {
        t_scan[k] = uint4(0);
    }
    if (block < last) {
        for (uint k = 0; k < VEC4_SPT; k++) {
            t_scan[k] = scan_in[i];
            t_scan[k].y += t_scan[k].x;
            t_scan[k].z += t_scan[k].y;
            t_scan[k].w += t_scan[k].z;
            i += lane_count;
        }
    }
    if (block == last) {
        for (uint k = 0; k < VEC4_SPT; k++) {
            if (i < info.vec_size) {
                t_scan[k] = scan_in[i];
                t_scan[k].y += t_scan[k].x;
                t_scan[k].z += t_scan[k].y;
                t_scan[k].w += t_scan[k].z;
            }
            i += lane_count;
        }
    }
    uint prev = 0;
    let lane_mask = lane_count - 1;
    let circular_shift = (laneid + lane_mask) & lane_mask;
    for (uint k = 0; k < VEC4_SPT; k++) {
        let t = WaveShuffle(inclusive_add(t_scan[k].w), circular_shift);
        t_scan[k] += select(laneid != 0, t, 0) + prev;
        prev += WaveReadLaneAt(t, 0);
    }
    if (laneid == 0) {
        wg_reduce[sid] = prev;
    }
    GroupMemoryBarrierWithGroupSync();

    // a scan of the wave totals, by levels of the wave size
    uint offset0 = 0;
    uint offset1 = 0;
    let lane_log = firstbitlow(lane_count);
    let spine_size = BLOCK_DIM >> lane_log;
    let aligned_size = 1u << ((firstbitlow(spine_size) + lane_log - 1) / lane_log * lane_log);
    for (uint j = lane_count; j <= aligned_size; j <<= lane_log) {
        let i0 = ((threadid + offset0) << offset1) - offset0;
        let pred0 = i0 < spine_size;
        let t0 = inclusive_add(select(pred0, wg_reduce[i0], 0));
        if (pred0) {
            wg_reduce[i0] = t0;
        }
        GroupMemoryBarrierWithGroupSync();
        if (j != lane_count) {
            let rshift = j >> lane_log;
            let i1 = threadid + rshift;
            if ((i1 & (j - 1)) >= rshift) {
                let pred1 = i1 < spine_size;
                let t1 = select(pred1, wg_reduce[((i1 >> offset1) << offset1) - 1], 0);
                if (pred1 && ((i1 + 1) & (rshift - 1)) != 0) {
                    wg_reduce[i1] += t1;
                }
            }
        } else {
            offset0++;
        }
        offset1 += lane_log;
    }
    GroupMemoryBarrierWithGroupSync();

    // add the blocks before and the waves before
    let before = select(block != 0, reduction[block - 1], 0) + select(sid != 0, wg_reduce[sid - 1], 0);
    i = s_offset + dev_offset;
    if (block < last) {
        for (uint k = 0; k < VEC4_SPT; k++) {
            scan_out[i] = t_scan[k] + before;
            i += lane_count;
        }
    }
    if (block == last) {
        for (uint k = 0; k < VEC4_SPT; k++) {
            if (i < info.vec_size) {
                scan_out[i] = t_scan[k] + before;
            }
            i += lane_count;
        }
    }
}
