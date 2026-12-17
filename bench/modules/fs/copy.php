<?php
// Copies a tree of 20,000 files, counts the copies, and removes them (PHP has no copy of a folder: by hand).
function copy_tree(string $from, string $to): void {
    mkdir($to);
    foreach (scandir($from) as $name) {
        if ($name === "." || $name === "..") {
            continue;
        }
        is_dir("$from/$name") ? copy_tree("$from/$name", "$to/$name") : copy("$from/$name", "$to/$name");
    }
}

$to = $argv[1] . "/copy";
copy_tree($argv[1] . "/tree", $to);
$all = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($to, FilesystemIterator::SKIP_DOTS), RecursiveIteratorIterator::CHILD_FIRST);
$n = 0;
foreach ($all as $f) {
    $n += $f->isFile() ? 1 : 0;
}
echo $n, "\n";
foreach ($all as $f) {
    $f->isDir() ? rmdir($f->getPathname()) : unlink($f->getPathname());
}
rmdir($to);
