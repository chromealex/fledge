<?php
// Call overhead of C functions through FFI: `php calls.php LIB add N` or `php calls.php LIB text N`
$lib = FFI::cdef("int64_t add(int64_t a, int64_t b); int64_t text_len(const char *s);", $argv[1]);
$n = (int)$argv[3];
$s = 0;
if ($argv[2] == "add") {
    for ($i = 0; $i < $n; $i++) {
        $s = $lib->add($s, $i);
    }
} else {
    $t = "hello, fledge";
    for ($i = 0; $i < $n; $i++) {
        $s += $lib->text_len($t);
    }
}
echo $s, "\n";
