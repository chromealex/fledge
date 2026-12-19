# For tests that link libfledge.a into a C program; source it after $root and $lib are set.
# libs: what the program links besides libfledge.a; host_out: a filter without the \r of Windows
libs="-lm -lpthread"
case "$(uname -s)" in
Linux) libs="$libs -ldl" ;;
MINGW* | MSYS*)
    libs="$libs -lws2_32 -luserenv -lntdll -lbcrypt -lsynchronization -ladvapi32 -lshell32" # what Rust's std needs
    root=$(cygpath -m "$root") lib=$(cygpath -m "$lib") ;;
esac
host_out() { tr -d '\r'; }
