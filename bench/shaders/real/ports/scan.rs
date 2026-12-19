// The downsweep of a reduce-then-scan prefix sum (Thomas Smith, GPUPrefixSums, rts.wgsl; MIT): each workgroup of
// 256 scans 1024 UVec4s with subgroup scans, a scan of the subgroup totals in shared memory, and the inclusive sums
// of the blocks before it (the reduction that the reduce and spine passes leave).
#![no_std]
use spirv_std::arch::{subgroup_broadcast, subgroup_inclusive_i_add, subgroup_shuffle, workgroup_memory_barrier_with_group_sync};
use spirv_std::glam::{UVec3, UVec4};
use spirv_std::spirv;

#[repr(C)]
pub struct Info {
    size: u32,
    vec_size: u32,
    thread_blocks: u32,
    _pad: u32,
}

const BLOCK_DIM: u32 = 256;
const VEC4_SPT: usize = 4;
const VEC_PART_SIZE: u32 = 1024;

#[spirv(compute(threads(256)))]
pub fn scan(
    #[spirv(local_invocation_id)] tid: UVec3,
    #[spirv(subgroup_local_invocation_id)] laneid: u32,
    #[spirv(subgroup_size)] lane_count: u32,
    #[spirv(workgroup_id)] wgid: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] info: &Info,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] scan_in: &[UVec4],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] scan_out: &mut [UVec4],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 3)] reduction: &[u32],
    #[spirv(workgroup)] wg_reduce: &mut [u32; 64],
) {
    let threadid = tid.x;
    let sid = threadid / lane_count;
    let block = wgid.x;
    let last = info.thread_blocks - 1;
    let s_offset = laneid + sid * lane_count * VEC4_SPT as u32;
    let dev_offset = block * VEC_PART_SIZE;

    // each invocation scans its 4 UVec4s within the subgroup
    let mut t_scan = [UVec4::ZERO; VEC4_SPT];
    let mut i = s_offset + dev_offset;
    if block < last {
        for k in 0..VEC4_SPT {
            t_scan[k] = scan_in[i as usize];
            t_scan[k].y += t_scan[k].x;
            t_scan[k].z += t_scan[k].y;
            t_scan[k].w += t_scan[k].z;
            i += lane_count;
        }
    }
    if block == last {
        for k in 0..VEC4_SPT {
            if i < info.vec_size {
                t_scan[k] = scan_in[i as usize];
                t_scan[k].y += t_scan[k].x;
                t_scan[k].z += t_scan[k].y;
                t_scan[k].w += t_scan[k].z;
            }
            i += lane_count;
        }
    }
    let mut prev = 0;
    let lane_mask = lane_count - 1;
    let circular_shift = (laneid + lane_mask) & lane_mask;
    for k in 0..VEC4_SPT {
        let t = subgroup_shuffle(subgroup_inclusive_i_add(t_scan[k].w), circular_shift);
        t_scan[k] += UVec4::splat(if laneid != 0 { t } else { 0 } + prev);
        prev += unsafe { subgroup_broadcast(t, 0) };
    }
    if laneid == 0 {
        wg_reduce[sid as usize] = prev;
    }
    workgroup_memory_barrier_with_group_sync();

    // a scan of the subgroup totals, by levels of the subgroup size
    let mut offset0 = 0;
    let mut offset1 = 0;
    let lane_log = lane_count.trailing_zeros();
    let spine_size = BLOCK_DIM >> lane_log;
    let aligned_size = 1u32 << ((spine_size.trailing_zeros() + lane_log - 1) / lane_log * lane_log);
    let mut j = lane_count;
    while j <= aligned_size {
        let i0 = ((threadid + offset0) << offset1) - offset0;
        let pred0 = i0 < spine_size;
        let t0 = subgroup_inclusive_i_add(if pred0 { wg_reduce[i0 as usize] } else { 0 });
        if pred0 {
            wg_reduce[i0 as usize] = t0;
        }
        workgroup_memory_barrier_with_group_sync();
        if j != lane_count {
            let rshift = j >> lane_log;
            let i1 = threadid + rshift;
            if (i1 & (j - 1)) >= rshift {
                let pred1 = i1 < spine_size;
                let t1 = if pred1 { wg_reduce[(((i1 >> offset1) << offset1) - 1) as usize] } else { 0 };
                if pred1 && ((i1 + 1) & (rshift - 1)) != 0 {
                    wg_reduce[i1 as usize] += t1;
                }
            }
        } else {
            offset0 += 1;
        }
        offset1 += lane_log;
        j <<= lane_log;
    }
    workgroup_memory_barrier_with_group_sync();

    // add the blocks before and the subgroups before
    let before_block = if block != 0 { reduction[(block - 1) as usize] } else { 0 };
    let before = before_block + if sid != 0 { wg_reduce[(sid - 1) as usize] } else { 0 };
    let mut i = s_offset + dev_offset;
    if block < last {
        for k in 0..VEC4_SPT {
            scan_out[i as usize] = t_scan[k] + UVec4::splat(before);
            i += lane_count;
        }
    }
    if block == last {
        for k in 0..VEC4_SPT {
            if i < info.vec_size {
                scan_out[i as usize] = t_scan[k] + UVec4::splat(before);
            }
            i += lane_count;
        }
    }
}
