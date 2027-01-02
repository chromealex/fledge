//! What the Cranelift JIT needs, for `fledge run` (main.rs) and for embedded programs (embed_jit.rs): the target
//! and the runtime functions that machine code calls.
use cranelift::prelude::*;

macro_rules! runtime {
    ($($n:ident),* $(,)?) => {
        #[allow(clashing_extern_declarations)] // interp.rs declares them with their types
        extern "C" { $(fn $n();)* }
        /// the runtime functions that machine code calls, by name
        pub const SYMS: &[(&str, unsafe extern "C" fn())] = &[$((stringify!($n), $n)),*];
    };
}
runtime!(
    tn_panic, tn_assert_cmp, tn_alloc, tn_concat, tn_concat_n, tn_append, tn_mark, tn_release, tn_streq, tn_slice, tn_chr, tn_str_int, tn_str_u64, tn_str_float,
    tn_str_bool, tn_str_bytes, tn_name, tn_str_f32, tn_print_f32, tn_parse_f32, tn_i128_f32, tn_u128_f32, tn_print, tn_print_int, tn_print_u64, tn_print_float, tn_print_bool, tn_arr_new, tn_arr_fill, tn_grow,
    tn_args, tn_globals, tn_read_input, tn_read_file, tn_write_file, tn_file_exists, tn_snap, tn_exit, tn_unhandled, tn_contract, tn_call_at, tn_call_take,
    tn_parse_int, tn_parse_float, tn_is_int, tn_is_float,
    tn_strcmp, tn_find, tn_split, tn_join, tn_sort, tn_sort_by,
    tn_map_new, tn_map_find, tn_map_at, tn_map_put, tn_map_put_made, tn_map_put_done, tn_map_del, tn_map_keys,
    tn_div_i128, tn_div_u128, tn_over_i128, tn_over_u128, tn_i128_f, tn_u128_f, tn_str_i128, tn_str_u128, tn_no_fit, tn_box, tn_parse_i128, tn_parse_u128, tn_f2i128, tn_f2u128, tn_fold_i128, tn_fold_u128, tn_index_i128,
    tn_fold, tn_hash64, tn_range, tn_reverse, tn_unique, tn_index, tn_replace, tn_strip, tn_case, tn_starts, tn_ends,
    tn_arr_copy, tn_map_copy, tn_map_own, tn_map_put_box, tn_sort_keys, tn_sorter_new, tn_sorter_next, tn_arr_slice, tn_insert, tn_remove_at, tn_cstr, tn_cstr_in, tn_cstr_at, tn_cstr_reset, tn_from_cstr,
    tn_side_enter, tn_side_exit, tn_drop_rest, tn_side_drop, tn_set_in, tn_use, tn_unuse, tn_keep_str, tn_keep_made, tn_map_del_drop, tn_map_put_ks, tn_map_del_ks, tn_append_in, tn_grow_in, tn_map_put_in, tn_alloc_in, tn_arr_new_in, tn_ks_take, tn_ks_set, tn_ksd_take, tn_ks_set_d, tn_drop_ks, tn_drop_unless, tn_split_next, tn_split_count, tn_drop_text, tn_strip_own, tn_case_own,
    tn_del_in, tn_del_out, tn_del_round, tn_del_new, tn_del, tn_del_opt, tn_del_all, tn_some, tn_del_arr, tn_del_map, tn_del_alive, tn_del_box, tn_del_boxes, tn_del_arr_new, tn_del_arr_fill, tn_del_map_new,
    tn_side_enter_f, tn_side_enter_ks, tn_ks_pass, tn_side_round, tn_drop_in, tn_keep_new, tn_keep_ks, tn_map_put_drop, tn_map_new_in,
    tn_conc, tn_tr_enter, tn_tr_set, tn_tr_line, tn_objc_pool, tn_objc_loop, tn_objc_round, tn_objc_take, tn_cb_frees, tn_cb_hold, tn_cb_began, tn_keep_obj, tn_keep_handle,
);

/// Windows: the runtime functions with an i128, as Cranelift calls them there (see clif::compile)
#[cfg(windows)]
macro_rules! wide {
    ($($n:ident),*) => {
        extern "C" { $(fn $n();)* }
        pub const WIDE_SYMS: &[(&str, unsafe extern "C" fn())] = &[$((stringify!($n), $n)),*];
    };
}
#[cfg(windows)]
wide!(tn_div_i128_w, tn_div_u128_w, tn_over_i128_w, tn_over_u128_w, tn_i128_f_w, tn_u128_f_w, tn_i128_f32_w, tn_u128_f32_w, tn_str_i128_w, tn_str_u128_w, tn_no_fit_w, tn_box_w, tn_parse_i128_w, tn_parse_u128_w, tn_f2i128_w, tn_f2u128_w, tn_fold_i128_w, tn_fold_u128_w, tn_index_i128_w);
#[cfg(not(windows))]
pub const WIDE_SYMS: &[(&str, unsafe extern "C" fn())] = &[];

/// The target of machine code: `pic` for objects that are linked, `native` for this processor only.
pub fn isa(pic: bool, native: bool) -> cranelift::codegen::isa::OwnedTargetIsa {
    let mut f = settings::builder();
    f.set("opt_level", "speed").unwrap();
    f.set("is_pic", if pic { "true" } else { "false" }).unwrap();
    f.set("enable_llvm_abi_extensions", "true").unwrap(); // passes an i128 in registers, like C
    f.set("enable_multi_ret_implicit_sret", "true").unwrap(); // a value struct comes back as many values (spec/values.md)
    f.set("use_colocated_libcalls", "false").unwrap();
    f.set("unwind_info", "false").unwrap(); // nothing unwinds through Fledge code
    if crate::profile::on() {
        f.set("preserve_frame_pointers", "true").unwrap(); // `fledge profile` reads the stack
    }
    if cfg!(windows) {
        // Windows commits the stack one guard page at a time, so frames of more than 4 KiB must touch each page
        f.set("enable_probestack", "true").unwrap();
        f.set("probestack_strategy", "inline").unwrap();
    }
    f.set("enable_verifier", if cfg!(debug_assertions) { "true" } else { "false" }).unwrap();
    cranelift_native::builder_with_options(native).unwrap().finish(settings::Flags::new(f)).unwrap()
}

