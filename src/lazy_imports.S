// Lazy binding of libSystem functions for the `fledge` program on ARM64 Macs (build.rs links this file).
//
// dyld looks up every function a program imports before main starts, used or not: about 43,000 instructions each,
// which for the 290 of `fledge` was 8 of the 27 million instructions of a hello. Each function listed below gets a definition of
// its own here, which the linker prefers to the library's: a jump through a slot. The first call finds the real
// function with dlsym and puts it in the slot.
//
// Not in the list, so bound at start as usual:
// - what every run needs, and hot functions (malloc, memcpy, strlen, ...);
// - what runs between fork and exec, or in a signal handler, where dlsym may not be called (dup2, execvp, _exit,
//   write, sigaction, ...);
// - dlopen, dlclose and dlerror: the dlsym of a first call would clear the text that dlerror is about to give;
// - setjmp and its kin, and __chkstk_darwin, which keeps registers that dlsym does not;
// - variables (environ, __stdoutp, ...): a stub in their place is not a variable, and the program would crash.
// A function that is missing here works too; it only costs its lookup at the start. One that nothing uses any more
// is dropped by the linker (-dead_strip).
#if defined(__APPLE__) && defined(__aarch64__)

.macro LAZY name
    .section __TEXT,__text,regular,pure_instructions
    .private_extern _\name
    .globl _\name
    .p2align 2
_\name:
    adrp x16, Lslot_\name@PAGE
    ldr x16, [x16, Lslot_\name@PAGEOFF]
    br x16
Lfind_\name:
    adrp x16, Lslot_\name@PAGE
    add x16, x16, Lslot_\name@PAGEOFF
    adrp x17, Lname_\name@PAGE
    add x17, x17, Lname_\name@PAGEOFF
    b lazy_bind
    .section __TEXT,__cstring,cstring_literals
Lname_\name:
    .asciz "\name"
    .section __DATA,__data
    .p2align 3
Lslot_\name:
    .quad Lfind_\name
.endm

    .text
    .p2align 2
// x16: the slot, x17: the name. Every register that may hold an argument is kept.
lazy_bind:
    .cfi_startproc
    stp x29, x30, [sp, #-240]!
    .cfi_def_cfa_offset 240
    .cfi_offset w30, -232
    .cfi_offset w29, -240
    mov x29, sp
    stp x0, x1, [sp, #16]
    stp x2, x3, [sp, #32]
    stp x4, x5, [sp, #48]
    stp x6, x7, [sp, #64]
    stp x8, x16, [sp, #80]
    stp q0, q1, [sp, #96]
    stp q2, q3, [sp, #128]
    stp q4, q5, [sp, #160]
    stp q6, q7, [sp, #192]
    str x17, [sp, #224]
    mov x0, #-1                     // RTLD_NEXT: the libraries after this program
    mov x1, x17
    bl _dlsym
    cbz x0, 1f
    ldp x8, x16, [sp, #80]
    str x0, [x16]                   // the same value from every thread
    mov x16, x0
    ldp q0, q1, [sp, #96]
    ldp q2, q3, [sp, #128]
    ldp q4, q5, [sp, #160]
    ldp q6, q7, [sp, #192]
    ldp x0, x1, [sp, #16]
    ldp x2, x3, [sp, #32]
    ldp x4, x5, [sp, #48]
    ldp x6, x7, [sp, #64]
    ldp x29, x30, [sp], #240
    br x16
1:  bl _abort
    .cfi_endproc

LAZY "fopen$DARWIN_EXTSN"
LAZY "realpath$DARWIN_EXTSN"
LAZY CCRandomGenerateBytes
LAZY _NSGetExecutablePath
LAZY _Unwind_Backtrace
LAZY _Unwind_DeleteException
LAZY _Unwind_GetCFA
LAZY _Unwind_GetDataRelBase
LAZY _Unwind_GetIP
LAZY _Unwind_GetIPInfo
LAZY _Unwind_GetLanguageSpecificData
LAZY _Unwind_GetRegionStart
LAZY _Unwind_GetTextRelBase
LAZY _Unwind_RaiseException
LAZY _Unwind_Resume
LAZY _Unwind_SetGR
LAZY _Unwind_SetIP
LAZY __assert_rtn
LAZY __maskrune
LAZY __memcpy_chk
LAZY __memset_chk
LAZY __sprintf_chk
LAZY __strcat_chk
LAZY __strcpy_chk
LAZY __strncat_chk
LAZY __swbuf
LAZY __tolower
LAZY __toupper
LAZY _dyld_get_image_header
LAZY _dyld_get_image_name
LAZY _dyld_get_image_vmaddr_slide
LAZY _dyld_image_count
LAZY accept
LAZY acos
LAZY acosf
LAZY acosh
LAZY arc4random_buf
LAZY asin
LAZY asinf
LAZY asinh
LAZY atan
LAZY atan2
LAZY atan2f
LAZY atanf
LAZY atoi
LAZY atoll
LAZY bind
LAZY clock_gettime_nsec_np
LAZY closedir
LAZY confstr
LAZY connect
LAZY cos
LAZY cosf
LAZY cosh
LAZY coshf
LAZY dirfd
LAZY dispatch_release
LAZY dispatch_semaphore_create
LAZY dispatch_semaphore_signal
LAZY dispatch_semaphore_wait
LAZY dispatch_time
LAZY exp
LAZY exp2
LAZY exp2f
LAZY expf
LAZY fclose
LAZY fdopendir
LAZY feof
LAZY ferror
LAZY fgetc
LAZY fmod
LAZY fmodf
LAZY fopen
LAZY fprintf
LAZY fputs
LAZY fread
LAZY freeaddrinfo
LAZY frexp
LAZY fseek
LAZY fsetattrlist
LAZY fstatat
LAZY ftell
LAZY gai_strerror
LAZY getaddrinfo
LAZY getcwd
LAZY getsockname
LAZY gettimeofday
LAZY gmtime_r
LAZY inet_pton
LAZY kevent
LAZY kqueue
LAZY ldexp
LAZY listen
LAZY localtime_r
LAZY log
LAZY log1p
LAZY log1pf
LAZY log2
LAZY log2f
LAZY logf
LAZY lstat
LAZY mach_port_deallocate
LAZY mach_thread_self
LAZY memmem
LAZY memset_pattern16
LAZY mkdir
LAZY mkdtemp
LAZY mkstemp
LAZY nanosleep
LAZY openat
LAZY opendir
LAZY pause
LAZY pipe
LAZY posix_spawn_file_actions_addclose
LAZY posix_spawn_file_actions_adddup2
LAZY posix_spawn_file_actions_destroy
LAZY posix_spawn_file_actions_init
LAZY posix_spawnattr_destroy
LAZY posix_spawnattr_init
LAZY posix_spawnattr_setflags
LAZY posix_spawnattr_setpgroup
LAZY posix_spawnattr_setsigdefault
LAZY posix_spawnp
LAZY pow
LAZY powf
LAZY pthread_attr_destroy
LAZY pthread_attr_getschedparam
LAZY pthread_attr_init
LAZY pthread_attr_setdetachstate
LAZY pthread_attr_setinheritsched
LAZY pthread_attr_setschedparam
LAZY pthread_attr_setschedpolicy
LAZY pthread_attr_setstacksize
LAZY pthread_cond_broadcast
LAZY pthread_cond_destroy
LAZY pthread_cond_init
LAZY pthread_cond_signal
LAZY pthread_cond_timedwait
LAZY pthread_cond_wait
LAZY pthread_create
LAZY pthread_detach
LAZY pthread_join
LAZY pthread_mutex_destroy
LAZY pthread_mutex_init
LAZY pthread_mutexattr_destroy
LAZY pthread_mutexattr_init
LAZY pthread_mutexattr_setpolicy_np
LAZY pthread_mutexattr_settype
LAZY qsort
LAZY readdir
LAZY readlink
LAZY recv
LAZY rename
LAZY rmdir
LAZY sched_get_priority_max
LAZY sched_get_priority_min
LAZY sched_yield
LAZY select
LAZY send
LAZY setsockopt
LAZY shutdown
LAZY sin
LAZY sinf
LAZY sinh
LAZY sinhf
LAZY socket
LAZY sprintf
LAZY strcasecmp
LAZY strchr
LAZY strcpy
LAZY strcspn
LAZY strdup
LAZY strerror
LAZY strerror_r
LAZY strftime
LAZY strncasecmp
LAZY strrchr
LAZY strstr
LAZY strtod
LAZY strtof
LAZY strtol
LAZY strtoll
LAZY sys_icache_invalidate
LAZY sysctlbyname
LAZY tan
LAZY tanf
LAZY tanh
LAZY tanhf
LAZY tcgetattr
LAZY tcsetattr
LAZY thread_get_state
LAZY time
LAZY ungetc
LAZY unlink
LAZY unlinkat
LAZY unsetenv
LAZY usleep
LAZY waitpid
LAZY wcsrtombs
LAZY writev

.subsections_via_symbols
#endif
